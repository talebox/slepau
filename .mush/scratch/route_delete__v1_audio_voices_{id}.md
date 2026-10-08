DELETE /v1/audio/voices/{id}

SUMMARY: delete a user voice; a built-in is refused by name

NOTES:
Deleting a **client-created** voice is the whole point of this route, and it is a **tombstone, not an unlink**: the audio, the transcript, the cached codes and `meta.json` **stay on disk exactly where they are**, the record gains `deleted_at` (unix seconds), and the id stays **reserved** — a later `POST` with the same name gets a **new** id, so a deleted voice can never be silently resurrected by a new upload.  From then on the voice is absent from `GET /v1/audio/voices`, refused **by name** on `POST /v1/audio/speech` (`voice_deleted`, not a `404`) and still answered by `GET /v1/audio/voices/{id}` with its `deleted_at` set.  The response is `{id, object: "voice.deleted", deleted: true, deleted_at}`.  
**Deleting twice is not an error**: an already-deleted voice answers the same `deleted_at` and rewrites nothing.  **A built-in cannot be deleted at all**: the default roster — the 100 harvested voices — is the product's floor, and the refusal is by name (`voice_is_builtin`, `403`) saying so and saying that only voices created through `POST /v1/audio/voices` (records under the writable root) can be.  The rule is structural rather than a flag: a record is built-in because of **where** its directory was found, so there is no writable copy of it to tombstone.  An id no root has is `404 voice_not_found`; without `--voice` the route refuses by name like the other three.

FIELDS:


REFUSALS:
- 400 no_speech_stage: this server was started without `--voice`: the roster's routes are present, the stage is not
- 403 voice_is_builtin: the record is under the default (built-in) roster root: the default roster is the product's floor and is not removable — the message names both roots and says that only a voice created through `POST /v1/audio/voices` can be deleted
- 404 voice_not_found: no root has a record with that id (the message lists the roster)
- 500 voice_store_failed: the tombstone could not be written into `meta.json` (permissions, a full disk) — nothing is unlinked, so a failed tombstone leaves the voice exactly as it was

EXAMPLE:
curl -sS -X DELETE http://127.0.0.1:8079/v1/audio/voices/jade
