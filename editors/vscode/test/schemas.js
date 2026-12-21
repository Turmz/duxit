// Use VS Code's JSON service against the Pages artifact before it goes live.
const assert = require("node:assert/strict");
const { execFileSync } = require("node:child_process");
const { mkdtempSync, readFileSync, rmSync } = require("node:fs");
const { tmpdir } = require("node:os");
const { join, resolve } = require("node:path");
const { pathToFileURL } = require("node:url");
const { ErrorCode, getLanguageService, TextDocument } = require("vscode-json-languageservice");

const site = resolve(process.argv[2]);
const cli = resolve(process.argv[3]);
const project = mkdtempSync(join(tmpdir(), "duxit-schema-"));

async function test() {
  execFileSync(cli, ["init"], { cwd: project });
  const config = readFileSync(join(project, "duxit.json"), "utf8");
  const configUrl = "https://duxit.dev/schema/v0.json";
  const ruleUrl = "https://duxit.dev/schema/rule.v0.json";
  assert.equal(JSON.parse(config).$schema, configUrl);
  const service = getLanguageService({
    schemaRequestService: async uri => {
      assert([configUrl, ruleUrl].includes(uri), uri);
      return readFileSync(join(site, new URL(uri).pathname), "utf8");
    },
  });
  service.configure({ validate: true, schemas: [{ uri: ruleUrl, fileMatch: ["frontmatter.json"] }] });

  async function check(name, text, invalid) {
    const uri = pathToFileURL(join(project, name)).href;
    async function diagnostics(version, content) {
      const doc = TextDocument.create(uri, "json", version, content);
      return service.doValidation(doc, service.parseJSONDocument(doc));
    }
    assert.deepEqual(await diagnostics(1, text), []);
    const errors = await diagnostics(2, JSON.stringify({ ...JSON.parse(text), ...invalid }));
    assert.equal(errors.length, 1, JSON.stringify(errors));
    assert.equal(errors[0].code, ErrorCode.EnumValueMismatch);
  }

  await check("duxit.json", config, { mode: "typo" });
  await check("frontmatter.json", '{"id":"project/example","severity":"warning"}', { severity: "typo" });
}

test().finally(() => rmSync(project, { recursive: true, force: true }));
