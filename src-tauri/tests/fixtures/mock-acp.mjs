#!/usr/bin/env node
// 테스트용 가짜 ACP 서버 (agy acp 흉내). stdio JSON-RPC 2.0, 한 줄에 메시지 하나.
// - initialize → authMethods: oauth-personal
// - session/new → sessionId, models (기본 gemini-4-neon-high → 클라이언트가 set_model 해야 함)
// - session/prompt → 권한 요청 1번 보내고(클라이언트는 거절해야 함), agent_message_chunk 로 JSON 을 나눠 보냄
//   프롬프트에 BROKEN_JSON_ONCE 가 있으면 첫 응답은 깨진 JSON
import readline from "node:readline";

let sessions = 0;
let brokenSent = false;
const pendingPerm = new Map();
let nextServerId = 1000;

const send = (o) => process.stdout.write(JSON.stringify(o) + "\n");
const rl = readline.createInterface({ input: process.stdin });

rl.on("line", async (line) => {
  let msg;
  try { msg = JSON.parse(line); } catch { return; }
  if (msg.method === undefined && msg.id !== undefined) {
    const cb = pendingPerm.get(msg.id);
    if (cb) { pendingPerm.delete(msg.id); cb(msg); }
    return;
  }
  const { id, method, params } = msg;
  switch (method) {
    case "initialize":
      send({ jsonrpc: "2.0", id, result: { protocolVersion: 1, agentInfo: { name: "mock-agy", version: "0.0.1" }, authMethods: [{ id: "oauth-personal", name: "Google" }], agentCapabilities: {} } });
      break;
    case "session/new": {
      sessions++;
      if (!params?.mcpServers) { send({ jsonrpc: "2.0", id, error: { code: -32602, message: "mcpServers required" } }); break; }
      send({ jsonrpc: "2.0", id, result: { sessionId: `s${sessions}`, models: { currentModelId: "gemini-4-neon-high", availableModels: [{ modelId: "gemini-4-neon-high" }, { modelId: "gemini-4-hydrogen-low" }] } } });
      break;
    }
    case "session/set_model":
      send({ jsonrpc: "2.0", id, result: {} });
      break;
    case "session/close":
      send({ jsonrpc: "2.0", id, result: {} });
      break;
    case "session/prompt": {
      const sid = params.sessionId;
      const text = params.prompt?.[0]?.text ?? "";
      // 권한 요청 → 거절 응답을 기다린다
      const permId = nextServerId++;
      const outcome = await new Promise((resolve) => {
        pendingPerm.set(permId, (m) => resolve(m.result?.outcome?.outcome));
        send({ jsonrpc: "2.0", id: permId, method: "session/request_permission", params: { sessionId: sid, toolCall: { title: "read file" }, options: [] } });
      });
      if (outcome !== "cancelled") {
        send({ jsonrpc: "2.0", id, error: { code: -1, message: "permission was not denied" } });
        break;
      }
      let body = JSON.stringify({ summary_ko: "에너지 보호막 수요가 높은 조합입니다.", highlights: ["T1 옵션"], concerns: [], extra_opportunities: [{ idea: "접미에 저항", confidence: "mid" }], recommendation: "craft" });
      if (text.includes("BROKEN_JSON_ONCE") && !brokenSent) { brokenSent = true; body = "{ broken json"; }
      const parts = [body.slice(0, 20), body.slice(20, 60), body.slice(60)];
      for (const p of parts) {
        send({ jsonrpc: "2.0", method: "session/update", params: { sessionId: sid, update: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: p } } } });
      }
      send({ jsonrpc: "2.0", method: "session/update", params: { sessionId: sid, update: { sessionUpdate: "usage_update", used: 10500 } } });
      send({ jsonrpc: "2.0", id, result: { stopReason: "end_turn" } });
      break;
    }
    default:
      if (id !== undefined) send({ jsonrpc: "2.0", id, error: { code: -32601, message: "method not found" } });
  }
});
