use std::{
	collections::{HashMap, VecDeque},
	path::PathBuf,
	sync::Arc,
	time::Instant,
};

use bimap::BiMap;
use samn_common::{
	node::{Board, Command, Limb, NodeAddress, NodeId, NodeInfo, Response},
	radio::DEFAULT_PIPE,
};
use schedule::Schedule;
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use self::spine::{Op, Rows, Stamped};
use crate::radio::{CommandMessage, RadioSyncType};

const HQADDRESS: u16 = 0x9797u16;
pub const HQ_PIPES: [u8; 2] = [
	DEFAULT_PIPE,
	DEFAULT_PIPE,
	// DEFAULT_PIPE + 1,
	// DEFAULT_PIPE + 2,
	// DEFAULT_PIPE + 3,
	// DEFAULT_PIPE + 4,
];

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct NodeUiData {
	pub name: String,
}

pub mod schedule;
pub mod spine;
pub mod union;

#[derive(Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct DB {
	/// Id <> Address
	pub addresses: BiMap<NodeId, NodeAddress>,
	pub node_ui_data: HashMap<NodeId, NodeUiData>,

	/// The schedule's whole text — a register in the log, whose *view* is
	/// `schedule.txt` next to the spine ([`DB::restate_schedule`]). The old
	/// blob carried it inline once; nothing reads that spelling any more.
	#[serde(skip)]
	pub schedule_raw: String,
	#[serde(skip)]
	pub schedule: Schedule,
	/// Where [`DB::restate_schedule`] writes; `None` writes nowhere (tests).
	#[serde(skip)]
	schedule_path: Option<PathBuf>,

	/// Instant (used to measure now - last), a fast way of checking elapsed time
	/// Last Message (u64) unix system time in nanoseconds
	///
	/// Uptime (u32) uptime of the node in seconds
	/// NodeInfo, heartbeat_interval & board version
	#[serde(skip)]
	pub radio_info: HashMap<NodeId, (Instant, u64, u32, Option<NodeInfo>)>,
	/// This is a cache for limbs, node_previews is the only allowed to create a new record.
	/// A zero length means for node_previews that it should recurse the logs and create the records.
	///
	/// Upon a radio message if a record exists it is updated with limbs.
	///
	/// This allows node_preview to not have to recurse the logs every time, making pulling the latest data
	/// incredibly fast.
	#[serde(skip)]
	pub limbs_cache: HashMap<NodeId, Vec<Limb>>,

	#[serde(skip)]
	pub command_id: u8,

	// Normal command messages get sent out after a message from a node
	//
	// The three queues below are `VecDeque`, not `LinkedList`: every use is
	// push at the back, pop at the front, or a `position` walk followed by
	// one middle removal — the shape a ring buffer is for. A linked list
	// paid a heap node per queued command for the same O(n) walk, and its
	// `remove`/`retain` were nightly-only, which is what kept this crate off
	// stable (docs/ram.md, T1).
	#[serde(skip)]
	pub command_messages: VecDeque<(CommandMessage, Option<oneshot::Sender<Response>>)>,

	/// Instant command messages get sent out immediately
	#[serde(skip)]
	pub command_messages_instant:
		VecDeque<(CommandMessage, Option<oneshot::Sender<Response>>)>,

	#[serde(skip)]
	pub response_callbacks: VecDeque<(u8, oneshot::Sender<Response>)>,

	/// The spine (`docs/family_services.md`, "samn — the antenna keeps its
	/// pen"): the writer's fact log, redb as the truth on disk. `None` is a
	/// DB that lives in memory only — the unit tests' default, and exactly
	/// what a blob-era DB was.
	#[serde(skip)]
	spine: Option<Arc<spine::Spine>>,
	/// Whether this box is the dataset's writer: the writer folds and
	/// serves, a carrier holds facts and serves none of them
	/// ([`DB::absorb_facts`]).
	#[serde(skip)]
	writer: bool,
	/// The box name this box's facts are authored under — its node name,
	/// set at boot. Empty on a keyless box (tests).
	#[serde(skip)]
	author: String,
}

impl DB {
	/// The spine, once [`spine::boot`] attached it — what the seal lane
	/// rides.
	pub fn spine(&self) -> Option<Arc<spine::Spine>> { self.spine.clone() }

	/// Is this box the dataset's writer — the one that folds?
	pub fn is_writer(&self) -> bool { self.writer }

	/// Installs the spine this box writes through and the standing it serves
	/// under: the writer folds and serves, a carrier holds facts and serves
	/// none of them. What [`spine::boot`] ends on, and what the tests build
	/// their boxes with.
	pub(crate) fn attach(
		&mut self,
		spine: Arc<spine::Spine>,
		writer: bool,
		author: impl Into<String>,
	) {
		self.spine = Some(spine);
		self.writer = writer;
		self.author = author.into();
	}

	/// The write-through: one durable transaction of row changes plus the
	/// facts that moved them, stamped with this box's own counters
	/// ([`common::spine::Spine::next_counter`] — one above every fact of
	/// this author the log holds).
	///
	/// A no-op without a spine (the unit tests' DB) and on a carrier, which
	/// mints nothing: samn's facts are the writer's word alone.
	fn commit(&self, rows: Rows, ops: Vec<Op>) {
		if !self.writer {
			return;
		}
		let Some(spine) = &self.spine else { return };
		let mut counter = spine.next_counter(&self.author);
		let stamped: Vec<Stamped> = ops
			.into_iter()
			.map(|op| {
				let fact = Stamped::new(counter, op);
				counter += 1;
				fact
			})
			.collect();
		spine.commit(rows, stamped, &self.author, true);
	}

	pub fn maybe_queue_update(&mut self, id_node_db: u32) -> bool {
		// Queue an update if node hasn't reported for > 3 * heartbeat_interval.
		// and there's 0 messages queued.
		if self
			.radio_info
			.get(&id_node_db)
			.map(|(last, _, _, info)| {
				if let Some(info) = info {
					(Instant::now() - *last).as_secs() > (info.heartbeat_interval * 3).into()
				} else {
					true
				}
			})
			.unwrap_or(true)
			&& self
				.command_messages
				.iter()
				.filter(|(m, _)| m.for_id.inner() == id_node_db)
				.count()
				== 0
		{
			self.command_messages.push_back((
				CommandMessage {
					for_id: id_node_db.into(),
					command: Command::Info,
				},
				None,
			));
			self.command_messages.push_back((
				CommandMessage {
					for_id: id_node_db.into(),
					command: Command::Limbs,
				},
				None,
			));
			true
		} else {
			false
		}
	}
	pub fn get_next_command_message(
		&mut self,
		id_node_db: u32,
	) -> Option<(u8, CommandMessage)> {
		let i = self
			.command_messages
			.iter()
			.position(|(m, _)| m.for_id.inner() == id_node_db)?;
		let (message, callback) = self.command_messages.remove(i)?;
		let command_id = self.next_command_id();
		// Add callback to another array with an id
		// so we know what to call later if we receive a response
		if let Some(callback) = callback {
			self.response_callbacks.push_back((command_id, callback));
		}
		Some((command_id, message))
	}
	pub fn get_next_instant_command_message(
		&mut self,
	) -> Option<(u8, NodeAddress, CommandMessage)> {
		// First we figure out command, then get its node address
		self
			.command_messages_instant
			.pop_front()
			.and_then(|(message, callback)| {
				self
					.addresses
					.get_by_left(&message.for_id.inner())
					.map(|node_address| (message, callback, *node_address))
			})
			.map(|(message, callback, node_address)| {
				// Then we process the command and send all we need back
				let command_id = self.next_command_id();
				if let Some(callback) = callback {
					self.response_callbacks.push_back((command_id, callback));
				}
				(command_id, node_address, message)
			})
	}
	pub fn get_response_callback(
		&mut self,
		id_command: u8,
	) -> Option<oneshot::Sender<Response>> {
		// Remove all callbacks that are closed
		self
			.response_callbacks
			.retain(|(_, callback)| !callback.is_closed());
		let i = self
			.response_callbacks
			.iter()
			.position(|(id_command_, _)| *id_command_ == id_command)?;
		self
			.response_callbacks
			.remove(i)
			.map(|(_, callback)| callback)
	}

	pub fn next_command_id(&mut self) -> u8 {
		let c = self.command_id;
		self.command_id = (self.command_id + 1) % samn_common::node::COMMAND_ID_MAX;
		c
	}
	pub fn commands(&self) -> Vec<&CommandMessage> {
		self.command_messages.iter().map(|(m, _)| m).collect()
	}

	/// Picks where to place this command:
	/// - either as an instant command, gets sent out immediately
	/// - or as a command that gets sent out after a message from a node
	///
	/// Returns wether a non-instant command was queued.
	pub fn queue_command(&mut self, command: RadioSyncType) -> bool {
		if let Some((_, _, _, Some(info))) = self.radio_info.get(&command.0.for_id.inner()) {
			if matches!(info.board, Board::SamnDC | Board::SamnSwitch) {
				self.command_messages_instant.push_back(command);
				return false;
			}
		}
		self.command_messages.push_back(command);
		true
	}

	// We'll give the nrf24 all addresses > HQADDRESS
	pub fn nrf24_addresses(&self) -> Vec<u16> {
		self
			.addresses
			.iter()
			.filter(|(_, addr)| **addr > HQADDRESS)
			.map(|(_, addr)| *addr)
			.collect()
	}

	// We'll give the cc1101 all addresses < HQADDRESS
	pub fn cc1101_addresses(&self) -> Vec<u16> {
		self
			.addresses
			.iter()
			.filter(|(_, addr)| **addr < HQADDRESS)
			.map(|(_, addr)| *addr)
			.collect()
	}

	/// Issuing an address won't be easy
	///
	/// We need to pull the corresponding address of each nrf/cc1101
	pub fn issue_address(&mut self, id: NodeId, is_nrf: bool) -> NodeAddress {
		if let Some(address) = self.addresses.get_by_left(&id).cloned() {
			address
		} else {
			let mut addresses = if is_nrf {
				self.nrf24_addresses()
			} else {
				self.cc1101_addresses()
			};

			addresses.sort();
			let new_address = if is_nrf {
				addresses.last().cloned().unwrap_or(HQADDRESS) + 1
			} else {
				addresses.first().cloned().unwrap_or(HQADDRESS) - 1
			};

			self.addresses.insert(id, new_address);
			// The writer's word, written down: the address is a fact before
			// any radio uses it, so a writer flip replays the same number.
			self.commit(
				Rows {
					addresses_put: vec![(id, new_address)],
					..Default::default()
				},
				vec![Op::AddressIssued {
					id,
					address: new_address,
					radio: if is_nrf {
						spine::Radio::Nrf24
					} else {
						spine::Radio::Cc1101
					},
				}],
			);

			new_address
		}
	}
	pub fn set_ui_data(&mut self, node_id: NodeId, ui_data: NodeUiData) {
		self.node_ui_data.insert(node_id, ui_data.clone());
		self.commit(
			Rows {
				ui_put: vec![(node_id, ui_data.clone())],
				..Default::default()
			},
			vec![Op::NodeNamed {
				id: node_id,
				name: ui_data.name.clone(),
			}],
		);
	}
}

#[cfg(test)]
mod tests;
