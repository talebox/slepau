use lazy_static::lazy_static;

lazy_static! {
	pub static ref MEDIA_FOLDER: String =
		std::env::var("MEDIA_FOLDER").unwrap_or_else(|_| "media_".into());
	/// Owner assigned to media files discovered on disk that the DB doesn't know about
	/// (e.g. after a crash where the DB wasn't saved). Defaults to the historical behavior.
	pub static ref MEDIA_LEGACY_OWNER: String =
		std::env::var("MEDIA_LEGACY_OWNER").unwrap_or_else(|_| "rubend".into());
	/// Internal nginx location prefix to hand resolved files off to
	/// (`X-Accel-Redirect`), e.g. `/_media/`.
	///
	/// Unset means this process streams the bytes itself. It has to be opt-in:
	/// naming a location nginx doesn't declare turns every download into a 404,
	/// and nothing in the binary can detect that. See `docs/media-planner.md`.
	pub static ref MEDIA_XACCEL: Option<String> = std::env::var("MEDIA_XACCEL")
		.ok()
		.map(|v| v.trim().to_string())
		.filter(|v| !v.is_empty())
		.map(|v| if v.ends_with('/') { v } else { format!("{v}/") })
		// A prefix that can't be a header value would be ignored per-request,
		// silently; say so once instead
		.filter(|v| {
			let ok = v.starts_with('/') && v.chars().all(|c| c.is_ascii_graphic());
			if !ok {
				log::error!("MEDIA_XACCEL '{v}' isn't an absolute ASCII path, ignoring it.");
			}
			ok
		});
}
