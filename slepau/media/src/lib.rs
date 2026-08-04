use lazy_static::lazy_static;

lazy_static! {
	pub static ref MEDIA_FOLDER: String =
		std::env::var("MEDIA_FOLDER").unwrap_or_else(|_| "media_".into());
	/// Owner assigned to media files discovered on disk that the DB doesn't know about
	/// (e.g. after a crash where the DB wasn't saved). Defaults to the historical behavior.
	pub static ref MEDIA_LEGACY_OWNER: String =
		std::env::var("MEDIA_LEGACY_OWNER").unwrap_or_else(|_| "rubend".into());
}
