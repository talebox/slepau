POST /v1/audio/voices

SUMMARY: create a voice: a reference clip plus its transcript, permanently in the roster

NOTES:
The body is a name, the reference clip (base64 WAV) and the clip's **exact transcript**, plus the optional character fields below.  The clip is stored **canonically** — 24 kHz mono s16le, padded with silence to a whole number of 80 ms frames (one prompt position is one 80 ms frame, and the codec encoder refuses a clip that is not a whole number of 25 Hz frames) — in a new directory named by the **id**, with the transcript in `transcript.txt`, the record in `meta.json` and the **cached RVQ codes** in `codes.bin`: magic, version, frame count, codebook count and **two** blake3 digests (the canonical PCM's and the payload's own), so a stale or tampered cache is *re-encoded*, never silently misread.  The codes are computed **here** (which is why a later speech request that names this voice pays no codec-encoder time) and that means a create **loads the stage** — it prices and loads it exactly as a speech request does, so the first create on a fresh server carries the lazy load.  
**The id** is the name's slug (`Jade` → `jade`), with a short hash suffix when the slug is taken — by another voice in **either** root, a **deleted** one included, because a tombstoned id stays reserved and a deleted voice must never be silently resurrected by a new upload — or when the slug is a speaker name or an alias (`s0`…`s9`, `alloy`, …), which `voice` resolves first and which would therefore make the id unreachable.  The id is the record's **directory name**, so it survives a restart, and it is what a later request passes as `voice`.  
**The budget is the operator's.**  A reference costs one prompt row per 80 ms frame of audio plus its transcript's estimated ids, so a clip too long for `--voice-max-prompt` (0 = the text encoder's own ladder, 2048 rows) is refused **by name with the numbers** (`reference_too_long`) here, before anything is written, rather than failing later at speech time.  
**`kind` is not in the record.**  A voice written while the writable root is pointed at the built-in path (the one-shot import `tools/voice_bank.py roster` runs) is `builtin` because of *where it is*, and its served `source` is the neutral code `external-reference`; the harvest's full provenance is disk-only.  The response is the created profile, byte for byte what `GET /v1/audio/voices/{id}` answers.

FIELDS:
- name req=True type=string default=None: what the voice is called, and where its **id** comes from: the name's slug (`Jade` → `jade`), with a short hash suffix when the slug is taken by another voice — in either root, a **deleted** one included, because a tombstoned id stays reserved — or by a speaker name or alias (`s0`…`s9`, `alloy`, …), which `voice` resolves first.  The id is the record's directory name, so it survives a restart and is what a later request passes as `voice`
- ref_audio req=True type=string (base64) default=None: the raw bytes of the reference clip, base64 — a RIFF/WAVE file.  It is read by this tree's own reader (PCM 8/16/24/32 and IEEE float 32, any channel count downmixed by mean, as the reference does) and stored **canonically**: 24 kHz mono s16le, padded with silence to a whole number of 80 ms frames (the codec encoder refuses a clip that is not a whole number of 25 Hz frames, and one prompt position is one 80 ms frame).  A rate other than 24 kHz is refused by name — this tree has no resampler
- ref_text req=True type=string default=None: the reference clip's **exact transcript** — cloning is in-context continuation, not a speaker embedding, so a voice with no transcript is not a request the model can honour (missing or blank is refused by name, with the numbers)
- language_code req=False type=string default=None: the clip's language, recorded and served back as the voice's character (never used to pick a model: one stage, one checkpoint)
- gender req=False type=string default=None: the voice's character, recorded and served on the profile
- age req=False type=string default=None: the voice's character, recorded and served on the profile
- accent req=False type=string default=None: the voice's character, recorded and served on the profile
- tone req=False type=string or array of strings default=None: the voice's character, recorded and served on the profile; the harvested bank's own records carry it as an array, so both spellings are taken and anything else (a number, an object, an array with a non-string in it) is refused by name
- description req=False type=string default=None: the voice's character, recorded and served on the profile (never spoken as an instruction: a clone prompt is the reference clip and its transcript)

REFUSALS:
- 400 no_speech_stage: this server was started without `--voice`: the roster's routes are present, the stage is not
- 400 name_required: `name` is missing, blank or not a string
- 400 ref_text_required: `ref_text` is missing or blank — cloning is in-context continuation, so a voice with no transcript is not a request the model can honour
- 400 ref_audio_required: `ref_audio` is missing or empty: the reference clip's raw bytes, base64
- 400 invalid_audio: `ref_audio` is not base64, not a RIFF/WAVE file, a width or format tag this tree's reader refuses, or a rate other than 24 kHz (there is no resampler here — the message carries the rate and the sample count it found)
- 400 reference_too_long: the clip's frames plus its transcript's estimated ids plus the template's own rows exceed the operator's `--voice-max-prompt` budget — the message carries the frames, the seconds, the estimated ids, the cost and the budget
- 400 reference_will_not_encode: the codec encoder refused the clip (its own message comes with it): the request is request-shaped, the audio is not
- 400 invalid_request_error: the body is not JSON or is not an object, or a field has the wrong type (`tone` not a string and not an array of strings included)
- 503 speech_stage_unavailable: the lazy load refused — a create needs the codec encoder, so it prices the stage like a speech request and carries both numbers
- 500 speech_failed: the stage failed while encoding the reference
- 500 voice_store_failed: the record could not be written under the writable root (permissions, a full disk), or it does not read back

EXAMPLE:
curl -sS -X POST http://127.0.0.1:8079/v1/audio/voices -H 'Content-Type: application/json' -d '{"name":"jade","ref_audio":"<base64 24 kHz mono WAV>","ref_text":"The quick brown fox …"}' -o jade.json
