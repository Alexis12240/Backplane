#!/usr/bin/env python3
"""What a turn costs in context, measured with no model and no account (README.md, "Without a model").

  replay.py serve PORT OUT SCRIPT.json     a stand-in for the Messages API on 127.0.0.1: it answers the real Claude CLI with the tool calls of
                                           SCRIPT, in order, and keeps every request as OUT/NNN.json (requests of the CLI's own, like a title,
                                           are not counted)
  replay.py report OUT [OUT2]              characters per request and over the turn, what they are made of, and the biggest tool answers;
                                           two folders are put side by side

The CLI, the hub, its prompt, its tools and KiCad are the real ones; only the model is a script, so the same calls are made before and after
a change and the difference is the change's. It does NOT say how many calls a model would make: `bench.py run` does, with real turns.
A script is a list of steps: {"name": tool, "input": {...}}, a list of those (one request, several calls), or {"text": "..."} to end.
$CWD and $KISTACK in a step are the project folder and the KiStack folder, read from the request itself."""
import base64, http.server, itertools, json, os, re, struct, sys, threading

L = lambda x: len(x if isinstance(x, str) else json.dumps(x, ensure_ascii=False, separators=(",", ":")))

def serve(port, out, script):
    os.makedirs(out, exist_ok=True); steps = json.load(open(script)); n = itertools.count(1); lock = threading.Lock()
    class H(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"
        def log_message(self, *a): pass
        def say(self, kind, body):
            self.send_response(200); self.send_header("content-type", kind); self.send_header("content-length", str(len(body))); self.end_headers()
            if self.command != "HEAD": self.wfile.write(body)
        def do_GET(self): self.say("application/json", b"{}")
        do_HEAD = do_GET
        def do_POST(self):
            b = self.rfile.read(int(self.headers.get("content-length", 0)))
            if "/messages" not in self.path or "count_tokens" in self.path: return self.say("application/json", b'{"input_tokens":1}')
            j = json.loads(b); text = json.dumps([j.get("system"), j["messages"]], ensure_ascii=False)
            turn = "mcp__backplane__" in json.dumps(j.get("tools") or [])
            step = {"text": "ok"}; i = 0
            if turn:
                with lock:
                    i = next(n); json.dump(j, open(f"{out}/{i:03d}.json", "w"), ensure_ascii=False)
                step = steps[i - 1] if i <= len(steps) else {"text": "done"}
                cwd = re.search(r"Primary working directory: ([^\\\"]+?)\\n", text); ks = re.search(r'kistack_skills root=\\\\?"([^\\"]+)', text) or re.search(r'kistack_skills root=\\"([^\\"]+)', text)
                s = json.dumps(step).replace("$CWD", cwd[1] if cwd else "").replace("$KISTACK", ks[1] if ks else ""); step = json.loads(s)
            blocks = [{"type": "tool_use", "id": f"toolu_{i:03d}_{k}", "name": c["name"], "input": c["input"]} for k, c in enumerate(step if isinstance(step, list) else [step])] if isinstance(step, list) or "name" in step else [{"type": "text", "text": step["text"]}]
            ev = [("message_start", {"message": {"id": f"msg_{i}", "type": "message", "role": "assistant", "model": j["model"], "content": [], "stop_reason": None, "stop_sequence": None, "usage": {"input_tokens": 1, "output_tokens": 1}}})]
            for k, c in enumerate(blocks):
                text_ = c["type"] == "text"
                ev += [("content_block_start", {"index": k, "content_block": {"type": "text", "text": ""} if text_ else {**c, "input": {}}}),
                       ("content_block_delta", {"index": k, "delta": {"type": "text_delta", "text": c["text"]} if text_ else {"type": "input_json_delta", "partial_json": json.dumps(c["input"])}}),
                       ("content_block_stop", {"index": k})]
            ev += [("message_delta", {"delta": {"stop_reason": "end_turn" if blocks[0]["type"] == "text" else "tool_use", "stop_sequence": None}, "usage": {"output_tokens": 1}}), ("message_stop", {})]
            self.say("text/event-stream", "".join(f"event: {k}\ndata: {json.dumps({'type': k, **v})}\n\n" for k, v in ev).encode())
    http.server.ThreadingHTTPServer(("127.0.0.1", port), H).serve_forever()

def image_tokens(b):
    """A PNG's cost as Anthropic counts it: width times height over 750 (the long side brought to 1568 first)."""
    try: w, h = struct.unpack(">II", base64.b64decode(b["source"]["data"][:64])[16:24])
    except Exception: return 1500
    k = min(1, 1568 / max(w, h)); return round(w * k * h * k / 750)
def read(out):
    rows = []; names = {}; answers = {}
    for f in sorted(x for x in os.listdir(out) if re.fullmatch(r"\d{3}\.json", x)):
        j = json.load(open(f"{out}/{f}")); r = {"system": sum(L(b.get("text", "")) for b in j["system"]), "tools": sum(L(t) for t in j["tools"] if not t.get("defer_loading")), "opening": 0, "calls": 0, "answers": 0, "images": 0}
        for m in j["messages"]:
            for b in [{"type": "text", "text": m["content"]}] if isinstance(m["content"], str) else m["content"]:
                if b["type"] == "tool_use": names[b["id"]] = (b["name"].rsplit("__", 1)[-1], b["input"]); r["calls"] += L(b["input"])
                elif b["type"] == "tool_result":
                    c = b.get("content") or ""; c = [{"type": "text", "text": c}] if isinstance(c, str) else c
                    t = sum(L(x) if x["type"] != "text" else L(x["text"]) for x in c if x["type"] != "image"); im = sum(image_tokens(x) for x in c if x["type"] == "image")
                    r["answers"] += t; r["images"] += im; answers[b["tool_use_id"]] = (t, im)
                elif b["type"] == "image": r["images"] += image_tokens(b)
                else: r["opening"] += L(b.get("text", ""))
        rows.append(r)
    return rows, [(names.get(k, ("?", {})), v) for k, v in answers.items()]
CPT = 3.6  # characters a token, about: JSON and English on Claude's tokenizer. An estimate, the same for both sides of a comparison
tok = lambda r: sum(v for k, v in r.items() if k != "images") / CPT + r["images"]
def report(outs):
    both = [read(o) for o in outs]
    for o, (rows, ans) in zip(outs, both):
        print(f"## {os.path.basename(o.rstrip('/'))}: {len(rows)} requests, about {sum(map(tok, rows)):,.0f} context tokens (first {tok(rows[0]):,.0f}, last {tok(rows[-1]):,.0f})")
        for k in rows[0]:
            s = sum(r[k] for r in rows) / (1 if k == "images" else CPT); print(f"   {k:8} {s:10,.0f}  {100 * s / sum(map(tok, rows)):4.0f}%")
        for (n, a), (t, im) in ans: print(f"   {t:7,} chars {im:6,} image tokens  {n} {json.dumps(a)[:90]}")
    if len(both) == 2:
        a, b = (sum(map(tok, x[0])) for x in both); print(f"## {a:,.0f} -> {b:,.0f} context tokens: {100 * (b / a - 1):+.1f}%")
if __name__ == "__main__":
    if sys.argv[1] == "serve": serve(int(sys.argv[2]), sys.argv[3], sys.argv[4])
    else: report(sys.argv[2:])
