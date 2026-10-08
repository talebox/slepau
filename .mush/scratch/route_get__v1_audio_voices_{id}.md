GET /v1/audio/voices/{id}

SUMMARY: one voice's profile, a deleted one included

NOTES:
The object is byte for byte the one the list carries, `kind` and all — and a **deleted** voice is answered here with its `deleted_at` set (unix seconds) rather than `404`: the record still exists on disk, the list omits it and the speech route refuses it by name, and answering it truthfully is the point of a tombstone over an unlink.  An id no root has is `404 voice_not_found`, whose message lists the roster.  Without `--voice` the route refuses by name like the other three: the roster is the stage's, so there is nothing to answer with.

FIELDS:


REFUSALS:
- 400 no_speech_stage: this server was started without `--voice`: the roster's routes are present, the stage is not
- 404 voice_not_found: no root has a record with that id (the message lists the roster; an id that could never be one — a path separator, a `..`, a leading dot — is this refusal too, never a path traversal)

EXAMPLE:
curl -sS http://127.0.0.1:8079/v1/audio/voices/jade
