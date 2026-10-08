GET /v1/audio/voices

SUMMARY: the voice roster: every voice a client can pass as `voice`

NOTES:
The roster is a **directory of directories**: one directory per voice under one of two roots, and the id is the directory's name — which is why an id survives a restart (the filesystem is the registry, not a table in memory).  

**Two roots, two kinds.**  The **writable** root (`--voice-bank`, default `/mnt/turbo/.tiny_cache0/voices`) is where `POST /v1/audio/voices` writes and `DELETE /v1/audio/voices/{id}` tombstones; the **built-in** root (`--voice-builtin-bank`, default `/mnt/turbo/breeze/bank/roster`) is the default roster — the bank import populates it, a served process never writes to it.  A voice is `kind: "builtin"` **iff its directory is under the built-in root** — derived from where the record was found at every read, never stored in the record where it could go stale — and `kind: "user"` otherwise.  A built-in is the product's floor: it cannot be deleted (`DELETE` refuses it by name, `voice_is_builtin`).  The two roots share **one id namespace**, so `voice: "<id>"` resolves either.  

**What one entry carries.**  The id, the name, `kind`, the id's `source` — the **neutral code** `external-reference` for a harvested voice under the built-in root and `upload` for a client's own, *never* the provenance, which is `meta.json`'s and marked disk-only — the transcript, the client's own character fields (language, gender, age, accent, tone(s), description, each present only if the client sent it), our measured facts (`frames`, `duration_s`, `peak_dbfs`, `rms_dbfs`), the profile's `seed`, `created_at`, `deleted_at`, and **`frames` as the prompt's own cost** — one prompt position per 80 ms frame of reference audio, which is what the request's budget arithmetic spends.  

**Deleted voices are absent here and nowhere else.**  Deletion is a **tombstone, not an unlink**: the audio, the transcript, the cached codes and `meta.json` stay on disk exactly where they are, the record gains `deleted_at` (unix seconds), and from then on it is **omitted from this list**, **refused by name on `POST /v1/audio/speech`** (`voice_deleted` — not a `404`: the record exists and it says why it cannot speak) and **still answered by `GET /v1/audio/voices/{id}` with its `deleted_at` set**, because the record genuinely still exists and answering it is the truthful thing.  The id stays **reserved**: a later `POST` of the same name gets a new id, so a deleted voice can never be silently resurrected.  

**An empty roster answers an empty list, not a 404** — the roster exists and has nothing in it.  Without `--voice` all four roster routes refuse by name (`no_speech_stage`), exactly as the speech route does: a voice is a clone reference and there is no stage to encode or speak one.

FIELDS:


REFUSALS:
- 400 no_speech_stage: this server was started without `--voice`: the roster's routes are present, the stage is not

EXAMPLE:
curl -sS http://127.0.0.1:8079/v1/audio/voices
