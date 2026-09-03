// The shared regexes (config/regex.toml, baked in by Parcel), in their own
// dependency-free module so the note renderer is testable in Node.
// `utils.js` re-exports them; import from either.

export const REGEX_TITLE = new RegExp(process.env.REGEX_TITLE)
export const REGEX_ACCESS = new RegExp(process.env.REGEX_ACCESS, "im")
export const REGEX_IMAGE = new RegExp(
	`\\(image\\/(${process.env.REGEX_PROQUINT})\\)`,
	"g"
)
export const REGEX_VIDEO = new RegExp(
	`\\(video\\/(${process.env.REGEX_PROQUINT})\\)`,
	"g"
)
export const REGEX_MEDIA = new RegExp(
	`\\(media\\/(${process.env.REGEX_PROQUINT})\\)`,
	"g"
)
export const REGEX_CHUNK = new RegExp(
	`\\(chunks?\\/(${process.env.REGEX_PROQUINT})\\)`,
	"g"
)
