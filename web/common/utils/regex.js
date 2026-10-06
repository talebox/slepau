// The shared regexes (config/regex.toml, baked in by Parcel), in their own
// dependency-free module so the note renderer is testable in Node.
// `utils.js` re-exports them; import from either.
//
// `TITLE`, `ACCESS` and `PROPERTY` are deliberately absent: they are the note
// grammar's own regions, read by `common/src/note.rs` and
// `chunk/src/format.rs`, and **nothing in JS parses a note's text**
// (`docs/notes.md`, "One grammar, Rust once, and nothing in JS"). A baked
// pattern here would be a twin to drift from — what the web renders is the
// `body` a view carries, and what it edits is fields.

export const REGEX_IMAGE = new RegExp(
	`\\(image\\/(${process.env.REGEX_PROQUINT})\\)`,
	"g"
)
export const REGEX_VIDEO = new RegExp(
	`\\(video\\/(${process.env.REGEX_PROQUINT})\\)`,
	"g"
)
export const REGEX_AUDIO = new RegExp(
	`\\(audio\\/(${process.env.REGEX_PROQUINT})\\)`,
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
