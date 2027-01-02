"""A stand-in for `agy` (no model, no account): plays the calls of turno.json through the server that mcp_config.json names, as agy does."""
import json, os, subprocess, sys, time
from pathlib import Path

args = sys.argv[1:]
if "--version" in args:
    print("0.0.0-ensayo")
    sys.exit()
if args[:1] == ["models"]:
    print("gemini-4-neon-medium  Gemini 4 Neon (Medium)")
    sys.exit()
sys.stdin.reconfigure(encoding="utf-8")
sys.stdout.reconfigure(encoding="utf-8")
json.loads(sys.stdin.readline())["message"]["content"]
cwd, sid = os.getcwd(), f"ensayo-{int(time.time())}"
served = json.loads((Path.home() / ".gemini/config/mcp_config.json").read_text(encoding="utf-8"))["mcpServers"]["backplane"]
server = subprocess.Popen([served["command"], *served["args"]], stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="utf-8", bufsize=1)
asked = 0


def emit(event, **body):
    print(json.dumps({"event": event, event: {"conversation_id": sid, **body}}), flush=True)


def rpc(method, params):
    global asked
    asked += 1
    server.stdin.write(json.dumps({"jsonrpc": "2.0", "id": asked, "method": method, "params": params}) + "\n")
    server.stdin.flush()
    while True:
        line = server.stdout.readline()
        if not line:
            sys.exit("the MCP server closed")
        got = json.loads(line)
        if got.get("id") == asked:
            return got.get("result") or got


rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "ensayo", "version": "1"}})
tools = {t["name"] for t in rpc("tools/list", {})["tools"]}
print(json.dumps({"event": "init", "conversation_id": sid, "init": {"model": "gemini-4-neon-medium", "cwd": cwd, "tools": [], "permission_mode": "always-proceed"}}), flush=True)
step = bad = 0
for turn in json.loads((Path(__file__).parent / "turno.json").read_text(encoding="utf-8")):
    for call in turn:
        if "mcp" not in call:
            continue
        step += 1
        params = json.loads(json.dumps(call["args"]).replace("$CWD", cwd.replace("\\", "/")))
        base = {"step_index": step, "step_type": "tool", "tool_name": "call_mcp_tool"}
        info = {"name": "call_mcp_tool", "parameters": {"ServerName": "backplane", "ToolName": call["mcp"], "Arguments": params}}
        emit("step_update", **base, state="ACTIVE", tool_info=info)
        began = time.time()
        got = rpc("tools/call", {"name": call["mcp"], "arguments": params})
        said = "".join(b.get("text", "") for b in got.get("content", [])) or json.dumps(got)[:500]
        bad += bool(got.get("isError") or got.get("error")) or call["mcp"] not in tools
        print(f"{call['mcp']}: {time.time() - began:.1f} s, error {got.get('isError')}: {said[:1500]}", file=open("../ensayo.log", "a", encoding="utf-8"))
        emit("step_update", **base, state="DONE", duration_seconds=time.time() - began, tool_info={**info, "output": said[:500]})
emit("step_update", step_index=step + 1, state="DONE", step_type="agent_response", text_delta=f"{bad} calls failed")
emit("result", status="SUCCESS", response="done", duration_seconds=1, num_turns=1, usage={"input_tokens": 1000, "output_tokens": 100, "thinking_tokens": 0, "cache_read_tokens": 9000, "total_tokens": 10100})
