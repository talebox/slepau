const text = ("The morning sun climbs past the hills while the quick brown fox jumps over the lazy dog. "
  + "Later we walked along the river and talked about nothing much at all. ").repeat(12);
console.error("chars", text.length);
const res = await fetch("http://tarak:4040/v1/audio/speech", {
  method: "POST", headers: { "Content-Type": "application/json" },
  body: JSON.stringify({ input: text, voice: "S0", response_format: "pcm", stream_format: "sse", chunk: true }),
});
console.error("status", res.status, res.headers.get("content-type"));
const reader = res.body.getReader();
const dec = new TextDecoder();
let buf = "", deltas = 0, bytes = 0, done = null;
for (;;) {
  const { value, done: fin } = await reader.read();
  if (fin) break;
  buf += dec.decode(value, { stream: true });
  for (;;) {
    const at = buf.indexOf("\n\n");
    if (at < 0) break;
    const frame = buf.slice(0, at); buf = buf.slice(at + 2);
    const line = frame.split("\n").find((l) => l.startsWith("data:"));
    if (!line) continue;
    const obj = JSON.parse(line.slice(5).trim());
    if (obj.type === "speech.audio.delta") { deltas++; bytes += Buffer.from(obj.audio ?? "", "base64").length; }
    else if (obj.type === "speech.audio.done") done = obj;
    else if (obj.type === "speech.audio.error") console.error("ERROR", obj);
  }
}
console.error("deltas", deltas, "pcm bytes", bytes);
console.error("done", JSON.stringify(done));
