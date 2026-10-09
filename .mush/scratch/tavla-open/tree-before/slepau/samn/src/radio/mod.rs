use core::str;
use std::{
	fmt::Debug,
	time::{Duration, Instant, SystemTime},
};

use common::{
	proquint::Proquint,
	samn::{log_info, log_limbs},
	socket::{ResourceMessage, SocketMessage},
	utils::{LockRecover, LockedAtomic},
};
use embedded_hal::digital::InputPin;
use linux_embedded_hal::{CdevPin, SpidevDevice};
use samn_common::{
	cc1101::{Cc1101, MachineState},
	node::{Command, Message, MessageData, Response},
	radio::*,
};
use serde::{Deserialize, Serialize};
use tokio::{
	sync::{broadcast, mpsc, oneshot, watch},
	time::timeout,
};

use crate::db::{self};
mod cc1101;
mod nrf24;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CommandMessage {
	pub for_id: Proquint<u32>,
	pub command: Command,
}

fn get_nanos() -> u64 {
	SystemTime::now()
		.duration_since(SystemTime::UNIX_EPOCH)
		.unwrap()
		.as_nanos()
		.try_into()
		.unwrap()
}

pub type RadioSyncType = (CommandMessage, Option<oneshot::Sender<Response>>);

pub async fn radio_service(
	db: LockedAtomic<db::DB>,
	mut shutdown_rx: watch::Receiver<()>,
	mut radio_rx: mpsc::Receiver<RadioSyncType>,
	tx_resource: broadcast::Sender<ResourceMessage>,
) {
	if std::env::var("RADIO").is_err() {
		println!("Radio is off, if you want it enabled, set RADIO environment.");
		return;
	}

	let mut chip = linux_embedded_hal::gpio_cdev::Chip::new("/dev/gpiochip0").unwrap();

	let (mut nrf24, mut irq_pin) = nrf24::init(&mut chip);
	let (mut cc1101, mut g2) = cc1101::init(&mut chip);

	nrf24.to_rx().unwrap();
	cc1101.to_rx().unwrap();
	// We set this here because calibration is performed from Iddle to RX / TX
	let mut last_calibration = Instant::now();
	println!("Receiving...");

	let send_commands_changed = |db: &db::DB| {
		tx_resource
			.send(SocketMessage::from(("commands", &db.commands())).into())
			.ok();
	};

	// Amount of times checkpoint info log will be printed
	let mut cc1101_checkpoint_n = 30;

	// Spawn the scheduler
	{
		let mut shutdown_rx = shutdown_rx.clone();
		let db = db.clone();

		tokio::spawn(async move {
			let mut interval = tokio::time::interval(Duration::from_secs(60));
			interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
			// interval.tick().await; // Let first instant tick happen
			loop {
				tokio::select! {
					_ = interval.tick() => {}
					_ = shutdown_rx.changed() => {
						break;
					}
				}
				let now = time::OffsetDateTime::now_local().unwrap();

				// Every minute check the scheduler
				let mut db = db.wlock();
				for event in db.schedule.events.clone() {
					// If it's time for the event
					if !event.time.matches(&now) {
						continue;
					}
					// If there's no other command messages
					if db
						.command_messages
						.iter()
						.filter(|(command, _)| command.for_id.inner() == event.id)
						.count()
						> 0
					{
						continue;
					}
					// Then queue the message
					db.command_messages.push_back((
						CommandMessage {
							for_id: event.id.into(),
							command: event.command.clone(),
						},
						None,
					));
				}
			}
		});
	}

	loop {
		let mut pin_awake = false;
		tokio::select! {
			Some(message) = radio_rx.recv() => {
				let non_instant_command = db.wlock().queue_command(message);
				if non_instant_command {
					send_commands_changed(&db.rlock());
				}
			}
			// Make polling functions for IRQ pins
			_ = poll_pin(&mut g2, true) => {pin_awake=true;}
			_ = poll_pin(&mut irq_pin, false) => {pin_awake=true;}
			_ = tokio::time::sleep(Duration::from_secs(5)) => {}
			_ = shutdown_rx.changed() => {
				break;
			}
		}

		// let rx_start = Instant::now();
		while let Ok((payload, is_nrf)) =
			receive_any(&mut nrf24, &mut cc1101, &mut irq_pin, &mut g2).await
		{
			// let rx_end = Instant::now();
			if let Ok((message, new_wire_format)) =
				Message::deserialize_from_bytes(payload.data())
					.map(|v| (v.0, true))
					.or_else(|_| {
						postcard::from_bytes::<Message>(payload.data()).map(|v| (v, false))
					}) {
				let id_node_db = payload
					.address()
					.and_then(|address| db.rlock().addresses.get_by_right(&address).copied());

				match (message.clone(), id_node_db, payload.address()) {
					(Message::SearchingNetwork(node_id), _, Some(payload_address)) => {
						// Only use node_id
						let node_addr = {
							let mut db = db.wlock();
							let known = db.addresses.contains_left(&node_id);
							let node_addr = db.issue_address(node_id, is_nrf);
							if !known {
								// A fresh pairing is a fact now — address, row and op in
								// one commit; wake the debounced seal so the pool follows.
								crate::serve::conf().notify_saved();
							}
							node_addr
						};
						// Send message
						let message = Message::Network(node_id, node_addr);
						// let tx_start = Instant::now();
						transmit_any(
							&mut nrf24,
							&mut cc1101,
							&message,
							payload_address,
							is_nrf,
							new_wire_format,
						)
						.await;
						// println!(
						// 	"Receive -> transmit {:?}, transmit delay {:?}",
						// 	rx_start - rx_end,
						// 	Instant::now() - tx_start
						// );
					},
					(
						Message::Message(MessageData::Response {
							id: id_command,
							response,
						}),
						Some(id_node_db),
						Some(payload_address),
					) => {
						let mut changed_commands = db.wlock().maybe_queue_update(id_node_db);

						// println!("hearbeats: {:?}\ncommand_messages: {:?}", heartbeats, command_messages);
						// Send a command to the node if one is available
						let command_message = db.wlock().get_next_command_message(id_node_db);
						if let Some((command_id, command_message)) = command_message {
							changed_commands = true;

							// Send command
							let message = Message::Message(MessageData::Command {
								id: command_id,
								command: command_message.command,
							});

							// let tx_start = Instant::now();
							transmit_any(
								&mut nrf24,
								&mut cc1101,
								&message,
								payload_address,
								is_nrf,
								new_wire_format,
							)
							.await;
							// println!(
							// 	"Receive -> transmit {:?}, transmit delay {:?}",
							// 	rx_end - tx_start,
							// 	Instant::now() - tx_start
							// );
						}

						// Log this message
						match &response {
							Response::Info(info) => {
								log_info(id_node_db, info);
								db.wlock()
									.radio_info
									.entry(id_node_db)
									.and_modify(|(_, _, _, _info)| {
										*_info = Some(info.clone());
									})
									.or_insert((Instant::now(), get_nanos(), 0, Some(info.clone())));
								// db.write()
								// 	.unwrap()
								// 	.limbs_cache
								// 	.entry(id_node_db)
								// 	.and_modify(|(_info, _)| *_info = Some(info.clone()));
							},
							Response::Limbs(limbs) => {
								let limbs = limbs.iter().flatten().cloned().collect::<Vec<_>>();
								log_limbs(id_node_db, &limbs);
								db.wlock()
									.limbs_cache
									.entry(id_node_db)
									.and_modify(|_limbs| *_limbs = limbs);
							},
							Response::Heartbeat(seconds) => {
								db.wlock()
									.radio_info
									.entry(id_node_db)
									.and_modify(|(_, _, seconds_, _)| {
										*seconds_ = *seconds;
									})
									.or_insert((Instant::now(), get_nanos(), *seconds, None));
							},
							_ => {},
						}
						// Call back anything that needed this command
						if let Some(callback) =
							id_command.and_then(|id| db.wlock().get_response_callback(id))
						{
							callback.send(response).ok();
						}
						// Update ui commands
						if changed_commands {
							send_commands_changed(&db.rlock());
						}
						// Update the heartbeat
						db.wlock()
							.radio_info
							.entry(id_node_db)
							.and_modify(|(instant, last, _, _)| {
								*instant = Instant::now();
								*last = get_nanos();
							})
							.or_insert((Instant::now(), get_nanos(), 0, None));
					},
					(Message::DebugMessage(_, message), _, _) => {
						if let Ok(string) = str::from_utf8(&message) {
							println!("Decoded message: '{string}'");
						}
					},
					_ => {},
				}
				println!(
					"{} Payload len {}, pin {}, addr {:?}, {:?}",
					// **The household's clock**, not the machine's
					// (`common::household`): the box's own lines are read by the
					// family, and a service that inherits no `TZ` stamps them in
					// the container's UTC — five hours into tomorrow's date.
					common::household::now().format("%a %b %e %T"),
					payload.len(),
					pin_awake,
					payload.address(),
					message
				);

				// Notify UI that this node changed
				tx_resource
					.send(ResourceMessage {
						message: SocketMessage {
							resource: format!(
								"nodes{}",
								if let Some(id_node_db) = id_node_db {
									format!("/{}", Proquint::from(id_node_db))
								} else {
									"".into()
								}
							),
							..Default::default()
						},
						..Default::default()
					})
					.ok();
			} else {
				// let text = std::str::from_utf8(&bytes).unwrap();
				println!(
					"Couldn't deserialize, payload received {} bytes: {:?}",
					payload.len(),
					payload.data()
				);
			}
		}

		// Send out instant message
		let instant_command = db.wlock().get_next_instant_command_message();
		if let Some((command_id, node_address, command_message)) = instant_command {
			// Send command
			let message = Message::Message(MessageData::Command {
				id: command_id,
				command: command_message.command,
			});

			let tx_start = Instant::now();
			transmit_any(&mut nrf24, &mut cc1101, &message, node_address, true, true).await;
			println!("Transmit delay {:?}", tx_start.elapsed());
		}

		if (Instant::now() - last_calibration).as_secs() > 30 {
			last_calibration = Instant::now();
			cc1101_checkpoint(&mut cc1101).await;
			if cc1101_checkpoint_n > 0 {
				cc1101_checkpoint_n -= 1;
				println!(
					"cc1101 checkpoint took {:?}, will log this {cc1101_checkpoint_n} more times.",
					Instant::now() - last_calibration
				);
			}
		}
	}
	nrf24.to_idle().unwrap();
	cc1101.to_idle().unwrap();
	println!("radios shut down.");
}

async fn receive_any<E0: Debug, R0: Radio<E0>, E1: Debug, R1: Radio<E1>>(
	nrf24: &mut R0,
	cc1101: &mut R1,
	nrf24_pin: &mut CdevPin,
	cc1101_pin: &mut CdevPin,
) -> nb::Result<(Payload, bool), E1> {
	match timeout(Duration::from_millis(50), async {
		nrf24
			.receive(nrf24_pin, None)
			.map(|v| (v, true))
			.or_else(|_| cc1101.receive(cc1101_pin, None).map(|v| (v, false)))
	})
	.await
	{
		Ok(v) => match v {
			Ok((payload, is_nrf)) => {
				if !payload.len_is_valid() {
					log::error!(
						"{} packet length {} isn't valid, discarding & flushing rx fifo",
						if is_nrf { "nrf24" } else { "cc1101" },
						payload.len()
					);
					if is_nrf {
						nrf24.flush_rx().unwrap();
					} else {
						cc1101.flush_rx().unwrap();
					}
					nb::Result::Err(nb::Error::WouldBlock)
				} else {
					Ok((payload, is_nrf))
				}
			},
			Err(e) => Err(e),
		},
		Err(delay) => {
			log::error!("Receiving took too long {:?}", delay);
			nb::Result::Err(nb::Error::WouldBlock)
		},
	}
}

async fn transmit<E: Debug, R: Radio<E>>(radio: &mut R, payload: &Payload) -> bool {
	// let spin_sleeper = spin_sleep::SpinSleeper::new(100_000)
	// .with_spin_strategy(spin_sleep::SpinStrategy::SpinLoopHint);

	radio
		.transmit_start(payload, &mut linux_embedded_hal::Delay)
		.unwrap(); // This enables ce
	// This is to wait for cc1101 to switch to TX mode
	// Because the polling only asks wether it's in Iddle
	// If this wasn't here transmit_start would send command probe and radio
	// could still be in Idle when we poll it.
	// tokio::time::sleep(Duration::from_micros(30)).await;
	// spin_sleeper.sleep_ns(30_000);

	let mut interval = tokio::time::interval(Duration::from_micros(100));
	interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
	interval.tick().await; // Let first instant tick happen
	loop {
		interval.tick().await; // This first await should be >= 100us long
		match radio.transmit_poll() {
			nb::Result::Ok(v) => {
				return v;
			},
			nb::Result::Err(e) => {
				match e {
					nb::Error::Other(e) => {
						log::error!("{:?}", e);
						return false;
					},
					nb::Error::WouldBlock => {
						// Keep polling
					},
				}
			},
		}
	}
}
async fn transmit_any<E0: Debug, R0: Radio<E0>, E1: Debug, R1: Radio<E1>>(
	nrf24: &mut R0,
	cc1101: &mut R1,
	message: &Message,
	address: u16,
	is_nrf: bool,
	new_wire_format: bool,
) {
	let payload = {
		let mut packet = [0u8; 32];
		let packet_l = if new_wire_format {
			message.serialize_to_bytes(&mut packet).unwrap()
		} else {
			postcard::to_slice(&message, &mut packet).unwrap().len()
		};
		Payload::new_with_addr_from_array(packet, packet_l, address, addr_to_rx_pipe(address))
	};
	let timeout_duration = Duration::from_millis(30);

	for _ in 0..3 {
		match timeout(timeout_duration, async {
			if is_nrf {
				let v = transmit(nrf24, &payload).await;
				nrf24.to_rx_async().await.unwrap();
				v
			} else {
				let v = transmit(cc1101, &payload).await;
				cc1101.to_rx_async().await.unwrap();
				v
			}
		})
		.await
		{
			Ok(success) => {
				println!(
					"{} {} bytes{}, {:?}",
					if success { "Sent" } else { "Failed sending" },
					payload.len(),
					if new_wire_format {
						" with new wire format"
					} else {
						""
					},
					message
				);
				break; // Don't keep retransmitting, we didn't timeout
			},
			Err(_) => {
				// We've now failed to transmit...
				// Let's try to go to idle, flush fifos and go back to rx.
				match timeout(timeout_duration, async {
					if is_nrf {
						nrf24.to_idle_async().await.unwrap();
						nrf24.flush_tx().unwrap();
						nrf24.flush_rx().unwrap();
						nrf24.to_rx_async().await.unwrap();
					} else {
						cc1101.to_idle_async().await.unwrap();
						cc1101.flush_tx().unwrap();
						cc1101.flush_rx().unwrap();
						cc1101.to_rx_async().await.unwrap();
					}
				})
				.await
				{
					Ok(_) => {
						log::error!(
							"Sending with {} took too long {:?}, flushed fifos & switched to rx just in case",
							if is_nrf { "nrf24" } else { "cc1101" },
							timeout_duration
						);
					},
					Err(_) => {
						log::error!(
							"CRITICAL, sending with {} took too long {:?}, and resetting back to a normal state also took too long :\\, don't know what else to do.",
							if is_nrf { "nrf24" } else { "cc1101" },
							timeout_duration
						);
					},
				}
			},
		};
	}
}

async fn poll_pin(pin: &mut CdevPin, state: bool) {
	loop {
		if if state {
			pin.is_high().unwrap()
		} else {
			pin.is_low().unwrap()
		} {
			break;
		}
		tokio::time::sleep(Duration::from_micros(400)).await;
	}
}

/// Checks radio state, flushes buffers and performs calibration
async fn cc1101_checkpoint(cc1101: &mut Cc1101<SpidevDevice>) {
	let marc_state = cc1101.get_marc_state().unwrap();
	if marc_state != MachineState::RX.value() {
		log::error!("cc1101 not in rx state, instead it's in: {marc_state}");
		cc1101.flush_rx().unwrap();
		cc1101.flush_tx().unwrap();
	}
	cc1101.to_idle().unwrap();
	cc1101.to_rx().unwrap();
}
