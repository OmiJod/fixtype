// A stand-in AI for testing FixType without a key or internet.
//   node scripts/fake-ai.mjs
// Then choose "Use another AI" with the address http://localhost:11435/v1
import { createServer } from "node:http";

const PORT = 11435;
const DELAY_MS = 1500;

createServer(async (request, response) => {
  const reply = (body) => {
    response.setHeader("content-type", "application/json");
    response.end(JSON.stringify(body));
  };
  if (request.url === "/v1/models") return reply({ data: [{ id: "fake-model" }] });

  let body = "";
  for await (const chunk of request) body += chunk;
  const { messages, response_format } = JSON.parse(body);
  const text = messages.at(-1).content.trim();
  const fields = response_format.json_schema.schema.required;
  const rewrites = Object.fromEntries(fields.map((name) => [name, `${text} (${name})`]));
  setTimeout(() => {
    reply({ choices: [{ message: { content: JSON.stringify(rewrites) }, finish_reason: "stop" }] });
  }, DELAY_MS);
}).listen(PORT, "127.0.0.1", () => console.log(`Fake AI ready on http://localhost:${PORT}/v1`));
