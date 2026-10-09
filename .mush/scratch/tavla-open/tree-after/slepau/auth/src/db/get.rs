use common::{
	proquint::Proquint,
	utils::{DataSlice, DbError, LockRecover},
};
use regex::Regex;
use serde::Deserialize;

use super::DBAuth;
use crate::user::UserView;

#[derive(Deserialize)]
#[serde(untagged)]
pub enum AnyFilter {
	Id(Proquint<u32>),
	String(String),
}
impl AnyFilter {
	pub fn to_regex(&self) -> Option<Regex> {
		if let AnyFilter::String(s) = self {
			return Regex::new(s).ok();
		}
		None
	}
}

impl DBAuth {
	/// The house's people, filtered and paged. One list — the role is a
	/// column, not a second page.
	pub fn get_users(
		&self,
		admin: &str,
		filter: Option<AnyFilter>,
		after: Option<String>,
	) -> Result<DataSlice<UserView>, DbError> {
		self.assert_admin(admin)?;

		let filter_regex = filter.as_ref().and_then(|f| f.to_regex());
		let users = self.users.values().map(|v| v.rlock()).filter(|v| {
			filter
				.as_ref()
				.map(|filter| match filter {
					AnyFilter::Id(_id) => false,
					AnyFilter::String(name) => {
						if let Some(regex) = &filter_regex {
							regex.is_match(&v.user)
						} else {
							v.user.contains(name.as_str())
						}
					},
				})
				.unwrap_or(true)
		});

		Ok(DataSlice {
			items: users
				.clone()
				.skip_while(|u| {
					after
						.as_ref()
						.map(|after| &u.user <= after)
						.unwrap_or(false)
				})
				.take(10)
				.map(|u| UserView::from(&*u))
				.collect(),
			total: users.count(),
		})
	}
}
