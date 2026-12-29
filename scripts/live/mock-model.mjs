// A local model that plays a fixed script, so a real agent client can run a
// whole session offline. It answers the four APIs the clients use: Anthropic
// Messages, OpenAI Responses, OpenAI Chat Completions and Gemini.
import http from "node:http"

/** What to stop, then remove, on Ctrl-C: the clients do not get that signal. */
export const running = new Set()
export const folders = new Set()
for (const signal of ["SIGINT", "SIGTERM"]) {
  process.once(signal, () => {
    for (const cleanup of [...running, ...folders]) cleanup()
    process.exit(1)
  })
}

/** `script` is a list of turns: `{tool, args}`, `{text}` or a function of the
 * request that returns one. `isMain(tools)`
 * tells an agent turn from side requests such as session titles. */
export async function startModel({ script, isMain }) {
  const requests = []
  const other = []
  const server = http.createServer(async (req, res) => {
    let raw = ""
    try {
      for await (const chunk of req) raw += chunk
    } catch {
      return // The client was stopped while it sent this.
    }
    const url = new URL(req.url, "http://localhost")
    let body = {}
    try {
      body = JSON.parse(raw || "{}")
    } catch {}
    const api = API.find(a => a.match.test(url.pathname) && req.method === "POST")
    if (!api) {
      other.push(`${req.method} ${url.pathname}`)
      const models = [{ id: "mock-model", object: "model", type: "model", name: "models/mock-model", display_name: "mock" }]
      res.writeHead(200, { "content-type": "application/json" })
      return res.end(JSON.stringify({ object: "list", data: models, models, input_tokens: 10, totalTokens: 10 }))
    }
    let turn = { text: "ok" }
    if (isMain(api.tools(body))) {
      turn = script[requests.length] ?? { text: "Finished." }
      if (typeof turn === "function") turn = turn(body)
      requests.push(body)
    } else other.push(`side request, tools: ${api.tools(body).join(" ")}`)
    const stream = body.stream === true || url.pathname.includes("stream")
    api.reply(res, turn, stream, `${requests.length}`)
  })
  await new Promise(done => server.listen(0, "127.0.0.1", done))
  return {
    url: `http://127.0.0.1:${server.address().port}`,
    requests,
    other,
    close: () => {
      server.closeAllConnections()
      server.close()
    },
  }
}

const json = (res, value) => {
  res.writeHead(200, { "content-type": "application/json" })
  res.end(JSON.stringify(value))
}
const events = (res, list, named) => {
  res.writeHead(200, { "content-type": "text/event-stream" })
  for (const e of list) res.write(`${named ? `event: ${e.type}\n` : ""}data: ${typeof e === "string" ? e : JSON.stringify(e)}\n\n`)
  res.end()
}

const API = [
  {
    match: /\/messages$/,
    tools: b => (b.tools ?? []).map(t => t.name),
    reply(res, turn, stream, n) {
      const block = turn.tool
        ? { type: "tool_use", id: `toolu_${n}`, name: turn.tool, input: turn.args }
        : { type: "text", text: turn.text }
      const stop_reason = turn.tool ? "tool_use" : "end_turn"
      const message = { id: `msg_${n}`, type: "message", role: "assistant", model: "mock-model", stop_sequence: null, usage: { input_tokens: 10, output_tokens: 10 } }
      if (!stream) return json(res, { ...message, content: [block], stop_reason })
      events(res, [
        { type: "message_start", message: { ...message, content: [], stop_reason: null } },
        { type: "content_block_start", index: 0, content_block: turn.tool ? { ...block, input: {} } : { type: "text", text: "" } },
        { type: "content_block_delta", index: 0, delta: turn.tool ? { type: "input_json_delta", partial_json: JSON.stringify(turn.args) } : { type: "text_delta", text: turn.text } },
        { type: "content_block_stop", index: 0 },
        { type: "message_delta", delta: { stop_reason, stop_sequence: null }, usage: { output_tokens: 10 } },
        { type: "message_stop" },
      ], true)
    },
  },
  {
    match: /\/responses$/,
    tools: b => (b.tools ?? []).map(t => t.name ?? t.type),
    reply(res, turn, stream, n) {
      const call = { id: `fc_${n}`, call_id: `call_${n}`, name: turn.tool, status: "completed" }
      const item = !turn.tool
        ? { type: "message", id: `msg_${n}`, role: "assistant", status: "completed", content: [{ type: "output_text", text: turn.text, annotations: [] }] }
        // A free-form tool such as Codex's apply_patch takes text, not JSON.
        : typeof turn.args === "string"
          ? { type: "custom_tool_call", ...call, input: turn.args }
          : { type: "function_call", ...call, arguments: JSON.stringify(turn.args) }
      const usage = { input_tokens: 10, output_tokens: 10, total_tokens: 20, input_tokens_details: { cached_tokens: 0 }, output_tokens_details: { reasoning_tokens: 0 } }
      const response = { id: `resp_${n}`, object: "response", model: "mock-model", status: "completed", output: [item], usage }
      if (!stream) return json(res, response)
      events(res, [
        { type: "response.created", response: { ...response, status: "in_progress", output: [] } },
        { type: "response.output_item.added", output_index: 0, item },
        { type: "response.output_item.done", output_index: 0, item },
        { type: "response.completed", response },
      ], true)
    },
  },
  {
    match: /\/chat\/completions$/,
    tools: b => (b.tools ?? []).map(t => t.function?.name),
    reply(res, turn, stream, n) {
      const message = turn.tool
        ? { role: "assistant", content: null, tool_calls: [{ index: 0, id: `call_${n}`, type: "function", function: { name: turn.tool, arguments: JSON.stringify(turn.args) } }] }
        : { role: "assistant", content: turn.text }
      const finish_reason = turn.tool ? "tool_calls" : "stop"
      const usage = { prompt_tokens: 10, completion_tokens: 10, total_tokens: 20 }
      const base = { id: `chat_${n}`, created: 0, model: "mock-model" }
      if (!stream) return json(res, { ...base, object: "chat.completion", choices: [{ index: 0, message, finish_reason }], usage })
      const chunk = { ...base, object: "chat.completion.chunk" }
      events(res, [
        { ...chunk, choices: [{ index: 0, delta: message, finish_reason: null }] },
        { ...chunk, choices: [{ index: 0, delta: {}, finish_reason }], usage },
        "[DONE]",
      ])
    },
  },
  {
    match: /:(stream)?[gG]enerateContent$/,
    tools: b => (b.tools ?? []).flatMap(t => t.functionDeclarations ?? []).map(f => f.name),
    reply(res, turn, stream) {
      const part = turn.tool ? { functionCall: { name: turn.tool, args: turn.args } } : { text: turn.text }
      const value = {
        candidates: [{ index: 0, content: { role: "model", parts: [part] }, finishReason: "STOP" }],
        usageMetadata: { promptTokenCount: 10, candidatesTokenCount: 10, totalTokenCount: 20 },
        modelVersion: "mock-model",
      }
      if (stream) events(res, [value])
      else json(res, value)
    },
  },
]
