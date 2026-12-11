import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { dirname, join, posix } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import baseline from "./gpui-invariants-baseline.json" with { type: "json" };

const root = fileURLToPath(new URL("../", import.meta.url));
const read = (path) => readFileSync(join(root, path), "utf8");
const matches = (text, pattern) => [...text.matchAll(pattern)].map((match) => match[1]);
const quoted = (text) => matches(text, /"([^"\n]+)"/g);
const withoutComments = (text) => text.replace(/\bb?r(#*)"[\s\S]*?"\1|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\\n])*'|`(?:\\.|[^`\\])*`|\/\/[^\n]*|\/\*[\s\S]*?\*\//g,
  (token) => token.startsWith("/") ? token.replace(/[^\n]/g, " ") : token);

function files(dir, filter) {
  return readdirSync(join(root, dir), { withFileTypes: true }).flatMap((entry) => {
    const path = `${dir}/${entry.name}`;
    if (entry.isDirectory() && !["node_modules", "tests", "race_lab", "fixtures"].includes(entry.name)) return files(path, filter);
    return entry.isFile() && filter(path) ? [path] : [];
  }).sort();
}

function block(text, pattern, name) {
  const match = pattern.exec(text);
  assert.ok(match?.[1]?.trim(), `cannot read ${name}`);
  return match[1];
}

function requireParity(wanted, actual, exceptions = {}) {
  assert.ok(wanted.length, "the source declares at least one item");
  const missing = new Set(wanted.filter((key) => !actual.has(key)));
  assert.deepEqual([...missing].filter((key) => !exceptions[key]).sort(), [], "missing GPUI equivalents");
  assert.deepEqual(Object.keys(exceptions).filter((key) => !missing.has(key)), [], "remove unused parity exemptions");
}

const rust = (dir) => files(dir, (path) => /\.rs$/.test(path) && !/(?:^|\/)[^/]*tests?\.rs$/.test(path));
const app = "crates/ardia-app/src";
const ui = "crates/ardia-ui/src";
const state = "crates/ardia-state/src";
const testModule = /^[ \t]*#\[cfg\((?:test|all\([^)]*\btest\b[^)]*\))\)\]\s*\n[ \t]*(?:pub(?:\([^)]*\))?\s+)?mod \w+\s*\{/gm;
const production = (text) => {
  const code = withoutComments(text);
  const literal = /\bb?r(#*)"[\s\S]*?"\1|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\\n])'/g;
  const blank = code.replace(literal, (token) => token.replace(/[^\n]/g, " "));
  let kept = "";
  let from = 0;
  for (const match of blank.matchAll(testModule)) {
    if (match.index < from) continue;
    let at = match.index + match[0].length - 1;
    for (let depth = 0; at < blank.length; at++) {
      if (blank[at] === "{") depth++;
      else if (blank[at] === "}" && --depth === 0) break;
    }
    kept += code.slice(from, match.index) + code.slice(match.index, at + 1).replace(/[^\n]/g, "");
    from = at + 1;
  }
  return kept + code.slice(from);
};

const settingsTargets = () => {
  const rows = read(`${ui}/settings/rows.rs`);
  const detail = read(`${ui}/settings/destination.rs`);
  return new Set([
    ...matches(block(rows, /(?:const fn meta|pub const fn title)[\s\S]*?match self \{([\s\S]*?)\n        \}/, "GPUI pane titles"), /=>\s*\(?\s*"([^"]+)"/g),
    ...matches(block(rows, /const SECTION_ALIASES[^=]+=[^\[]*\[([\s\S]*?)\];/, "GPUI pane aliases"), /\("([^"]+)", Pane::/g),
    ...matches(block(detail, /pub fn from_section[\s\S]*?match lower\.as_str\(\) \{([\s\S]*?)\n            _ =>/, "GPUI Settings destinations"), /"([a-z]+)"(?=[ |])/g),
  ].map((name) => name.toLowerCase()));
};

const explicitRoutes = (source) => matches(source, /(?:["'`])ardia:\/\/([a-z][a-z\d-]*(?:\/[a-z][a-z\d-]*)?)(?=[/?#"'\x60\\])/gi);
const isDestination = (route, native, sections) => {
  const [host, section] = route.toLowerCase().split("/");
  return native.has(host) && (host !== "settings" || !section || sections.has(section));
};

test("desktop internal URLs are routed and native routes render through the GPUI page dispatcher", () => {
  const core = read("packages/core/src/appUrls.ts");
  const appPages = quoted(block(core, /APP_PAGE_HOSTS\s*=\s*\[([^\]]+)\]/, "desktop app URL hosts"));
  const router = read(`${state}/omnibox/url.rs`);
  const appHosts = quoted(block(router, /const APP_PAGES[^=]+=[^\[]*\[([^\]]+)\]/, "GPUI app URL hosts"));
  const renderHosts = matches(block(read(`${ui}/pages/mod.rs`), /pub fn of\([\s\S]*?match [^\n]+\.as_str\(\) \{([\s\S]*?)\n        \}\)?/, "GPUI page dispatcher"), /"([a-z-]+)"\s*=>/g);
  const destinations = settingsTargets();
  const native = new Set([...appHosts.filter((host) => renderHosts.includes(host)), ...renderHosts.filter((host) => host === "newtab"), "settings"]);
  const desktopRouter = block(core, /export function appUrlRoute[\s\S]*?\{\n([\s\S]*?)^\}/m, "desktop app URL router");
  const gpuiRouter = block(router, /pub fn app_url_route[\s\S]*?\{\n([\s\S]*?)^\}/m, "GPUI app URL router");
  const builtin = matches(desktopRouter, /parts\.host === "([^"]+)"/g);
  for (const host of builtin) assert.match(gpuiRouter, new RegExp(`"${host}"\\s*=>`));
  requireParity([...appPages, ...builtin], native);
  const exceptions = {
    "crates/ardia-ui/src/pages/history_model.rs#flags": "Chromium diagnostic WebUI",
    "crates/ardia-app/src/sync_engine/adapters/mod.rs#game": "Legacy game URL retained for data migration",
  };
  const unrouted = [];
  for (const path of [...rust(ui), ...rust(app)]) {
    for (const url of explicitRoutes(production(read(path)))) {
      if (exceptions[`${path}#${url}`] || isDestination(url, native, destinations)) continue;
      unrouted.push(`${path} → ardia://${url}`);
    }
  }
  assert.deepEqual([...new Set(unrouted)], []);
});

test("desktop settings panes, sections and deep-link targets have a native counterpart", () => {
  const rows = read(`${ui}/settings/rows.rs`);
  const sections = new Set(matches(rows, /\brow\(\s*"([a-z]+)\.[^"]+"\s*,\s*\w+\s*,\s*"[^"]+"/g));
  requireParity(baseline.settingsPanes, sections);
  const nativeSections = new Set([...rows.matchAll(/\brow\(\s*"([a-z]+)\.[^"]+"\s*,\s*\w+\s*,\s*"([^"]+)"/g)].map(([, pane, title]) => `${pane}/${title}`));
  requireParity(baseline.settingsSections, nativeSections, {
    "profiles/For all profiles": "GPUI places the shared profile controls in their feature sections",
  });
  for (const section of baseline.settingsLinks) assert.ok(settingsTargets().has(section.toLowerCase()), `Settings destination ${section}`);
});

test("desktop default shortcuts and native menu actions are registered in GPUI", () => {
  const rustCatalog = read(`${state}/commands.rs`);
  const ids = new Map([...rustCatalog.matchAll(/^    (\w+) = "([^"]+)",/gm)].map(([, variant, id]) => [variant, id]));
  const rustSpecs = [...rustCatalog.matchAll(/\bspec\(\s*Command::(\w+),([\s\S]*?)(?=\bspec\(\s*Command::|^\];)/gm)];
  const nativeKeys = new Set(rustSpecs.flatMap(([, id, spec]) => matches(spec, /\.keys\(\s*&\[([\s\S]*?)\]\)/g).flatMap(quoted).map((key) => `${ids.get(id)} ${key}`)));
  const nativeMenus = production(read("crates/ardia-engine/src/macos/menu.rs"));
  const actions = new Set(matches(nativeMenus, /\bcommand\(\s*(?:&?format!\([^\n]+?\)|&entry\.title|"[^"]+")\s*,\s*"([^"]+)"/g));
  for (const id of matches(nativeMenus, /\bentries\(\s*&context\.\w+\s*,\s*"([^"]+)"/g)) actions.add(id);
  const menuBridge = production(read(`${app}/menu_bridge.rs`));
  const appMenuActions = matches(menuBridge, /^\s*"([^"]+)"(?:\s*\|\s*"[^"]+")*\s*=>/gm);
  requireParity([...actions], new Set([...ids.values(), ...appMenuActions]));
  const macSwitcher = block(rustCatalog, /const SWITCHER: [^=]+=[^\[]*\[([\s\S]*?)\];/, "GPUI tab switcher variants");
  for (const [, variant, keys] of macSwitcher.matchAll(/variant\("([^"]+)", [^\n]+?\.keys\(&\[([^\]]+)\]/g)) {
    for (const key of quoted(keys)) nativeKeys.add(`tabSwitcher:${variant} ${key}`);
  }
  assert.ok(baseline.defaultShortcuts.some((key) => key.startsWith("tabSwitcher:")), "the baseline declares tab switcher keys");
  requireParity(baseline.defaultShortcuts, nativeKeys);
});

function expressionAt(source, start) {
  let depth = 0;
  for (let at = start; at < source.length; at++) {
    const c = source[at];
    if (c === "(") depth++;
    if (c === ")" && --depth === 0) return source.slice(start, at + 1);
  }
  return "";
}

function splitUseBranches(text) {
  const out = [];
  let depth = 0;
  let start = 0;
  for (let i = 0; i < text.length; i++) {
    if (text[i] === "{") depth++;
    else if (text[i] === "}") depth--;
    else if (text[i] === "," && depth === 0) {
      const part = text.slice(start, i).trim();
      if (part) out.push(part);
      start = i + 1;
    }
  }
  const tail = text.slice(start).trim();
  if (tail) out.push(tail);
  return out;
}

function walkUseTree(tree, prefix, out) {
  const trimmed = tree.trim();
  if (!trimmed) return;
  const open = trimmed.indexOf("{");
  const close = trimmed.lastIndexOf("}");
  if (open !== -1 && close > open) {
    const head = trimmed.slice(0, open).trim().replace(/::\s*$/, "");
    const nextPrefix = [...prefix, ...head.split("::").map((s) => s.trim()).filter(Boolean)];
    for (const branch of splitUseBranches(trimmed.slice(open + 1, close))) {
      walkUseTree(branch, nextPrefix, out);
    }
    return;
  }
  const asMatch = trimmed.match(/^([\s\S]+?)\s+as\s+([A-Za-z_]\w*)$/);
  const pathPart = (asMatch ? asMatch[1] : trimmed).trim();
  const alias = asMatch ? asMatch[2] : null;
  if (alias === "_") return;
  const full = [...prefix];
  for (const rawSeg of pathPart.split("::")) {
    const seg = rawSeg.trim();
    if (!seg) continue;
    if (seg === "self" && full.length > 0) continue;
    full.push(seg);
  }
  if (full.length === 2 && full[0] === "std" && full[1] === "thread" && alias) {
    out.threadModules.add(alias);
  } else if (full.length === 3 && full[0] === "std" && full[1] === "thread") {
    if (full[2] === "spawn") out.spawnNames.add(alias ?? "spawn");
    else if (full[2] === "Builder") out.builderNames.add(alias ?? "Builder");
    else if (full[2] === "sleep") out.sleepNames.add(alias ?? "sleep");
    else if (full[2] === "*") {
      out.spawnNames.add("spawn");
      out.builderNames.add("Builder");
      out.sleepNames.add("sleep");
    }
  }
}

function threadImports(code) {
  const out = {
    threadModules: new Set(["thread"]),
    spawnNames: new Set(),
    builderNames: new Set(),
    sleepNames: new Set(),
  };
  for (const [, stmt] of code.matchAll(/\buse\b([\s\S]*?);/g)) {
    walkUseTree(stmt, [], out);
  }
  return {
    threadModules: [...out.threadModules],
    spawnNames: [...out.spawnNames],
    builderNames: [...out.builderNames],
    sleepNames: [...out.sleepNames],
  };
}

function threadTimers(source) {
  const code = production(source).replace(/"(?:\\.|[^"\\])*"/g, '""');
  const { threadModules, spawnNames, builderNames, sleepNames } = threadImports(code);
  const mods = threadModules.join("|");
  const builders = ["Builder", ...builderNames].join("|");
  const spawnAlts = [
    String.raw`(?:${mods})\s*::\s*spawn`,
    String.raw`(?:(?:${builders})::new\(\)[^;]*?|\bthread_builder)\s*\.\s*spawn`,
    ...spawnNames.map((name) => String.raw`(?<![.:])\b${name}`),
  ];
  const spawnRe = new RegExp(String.raw`\b(?:${spawnAlts.join("|")})\s*\(`, "g");
  const sleepAlts = ["sleep", "park_timeout", "recv_timeout", ...sleepNames];
  const bodyRe = new RegExp(String.raw`\b(?:${sleepAlts.join("|")})\s*\(|\b(?:loop\s*\{|while\b)`);
  return [...code.matchAll(spawnRe)].flatMap((m) => {
    const body = expressionAt(code, m.index + m[0].length - 1);
    if (!bodyRe.test(body)) return [];
    const before = code.slice(0, m.index);
    const owner = matches(before, /\bfn\s+(\w+)\s*(?=[(<])/g).at(-1) ?? "<module>";
    return [{ owner, line: before.split("\n").length }];
  });
}

test("app and UI timers and loops never add a dedicated worker thread", () => {
  const approved = {
    "calendar.rs#start": 1,
    "context_menu_share.rs#sweep_when_due": 1,
    "control_events.rs#note_url_change": 1,
    "control_events.rs#queue_for": 1,
    "control_events.rs#start_idle_thread": 1,
    "control_holds.rs#keep_refreshing_cli_holds": 1,
    "control_signals.rs#watch_user_idle": 1,
    "counted.rs#start": 1,
    "intro_music.rs#play": 1,
    "native_messaging.rs#resync_after_activation": 1,
    "plugins/official.rs#download": 1,
    "report.rs#save_draft": 1,
    "report.rs#send": 1,
    "scripting.rs#ticks": 1,
    "shutdown_watchdog.rs#arm": 1,
    "symbols.rs#warm_from_last_launch": 1,
    "tab_lifecycle.rs#start_tab_lifecycle": 1,
    "webkit/notifications.rs#show_web_notification": 1,
  };
  const found = new Map();
  for (const path of [...rust(app), ...rust(ui)]) {
    for (const { owner, line } of threadTimers(read(path))) {
      const key = `${path.replace(/^crates\/ardia-app\/src\//, "")}#${owner}`;
      found.set(key, [...(found.get(key) ?? []), line]);
    }
  }
  const extra = [...found].filter(([key, lines]) => (approved[key] ?? 0) !== lines.length);
  assert.deepEqual(extra.flatMap(([key, lines]) => [`${key} at line(s) ${lines.join(", ")}`]), [],
    "use TimerWheel, the runtime or an approved worker pool");
  assert.deepEqual(Object.keys(approved).filter((key) => !found.has(key)), [], "remove unused worker exemptions");
});

function threadSleeps(source) {
  const code = production(source).replace(/"(?:\\.|[^"\\])*"/g, '""');
  const { threadModules, spawnNames, builderNames, sleepNames } = threadImports(code);
  const mods = threadModules.join("|");
  const bare = (names) => names.map((name) => String.raw`(?<![.:])\b${name}\s*\(`);
  const spawns = [
    String.raw`\b(?:${mods})\s*::\s*(?:spawn\s*\(|Builder\b)`,
    ...builderNames.map((name) => String.raw`\b${name}::new\b`),
    ...bare(spawnNames),
  ];
  if (!new RegExp(spawns.join("|")).test(code)) return 0;
  const sleeps = [String.raw`\b(?:${mods})\s*::\s*sleep\s*\(`, ...bare(sleepNames)];
  return code.match(new RegExp(sleeps.join("|"), "g"))?.length ?? 0;
}

test("production code drops test modules at any indent", () => {
  const source = "fn live() {}\nmod inner {\n    #[cfg(test)]\n    mod tests {\n        fn t() { sleep(); }\n    }\n}\n";
  assert.ok(!production(source).includes("sleep"));
  assert.ok(production(source).includes("fn live"));
});

test("app and UI files that spawn threads keep their thread::sleep budget", () => {
  const found = Object.fromEntries([...rust(app), ...rust(ui)]
    .map((path) => [path.replace(/^crates\/ardia-app\/src\//, ""), threadSleeps(read(path))])
    .filter(([, count]) => count > 0));
  assert.deepEqual(found, {
    "context_menu_share.rs": 1,
    "control_events.rs": 2,
    "control_holds.rs": 1,
    "import_readers/dia_tabs.rs": 2,
    "intro_music.rs": 2,
    "ipc.rs": 1,
    "native_messaging.rs": 1,
    "plugins/official.rs": 1,
    "program_control_recovery.rs": 1,
    "report.rs": 1,
    "scripting.rs": 1,
    "shutdown_watchdog.rs": 1,
    "symbols.rs": 1,
    "sync_engine/drive/oauth.rs": 1,
    "sync_engine/mod.rs": 2,
    "webkit/page_safety.rs": 1,
  }, "use counted::schedule_under or counted::sleep_under instead of a sleeping thread");
});

test("UI window-rect hit tests never pick from an unordered HashMap", () => {
  const offenders = rust(ui).filter((path) => {
    const code = production(read(path)).replace(/\s+/g, "");
    return /HashMap<(?:WindowId,(?:ScreenRect,?>|Bounds<)|String,ScreenRect,?>)/.test(code) &&
      /\.(?:iter|values)\(\)\.find(?:_map)?\(/.test(code);
  });
  assert.deepEqual(offenders, []);
});

const drawsCaptionButtons = /caption_buttons::(?:caption_buttons|window_controls|window_controls_at|strip_peek_window_controls|corner_captions)\(/;

test("every UI window that draws caption buttons redraws when the desktop's button layout changes", () => {
  const drawing = rust(ui).filter((path) => !path.endsWith("/window/caption_buttons.rs") && drawsCaptionButtons.test(production(read(path))));
  assert.ok(drawing.length >= 3, `expected the browser, Settings and Little Ardia windows to draw caption buttons, found ${drawing}`);
  const deaf = drawing.filter((path) => !/\.observe_button_layout_changed\(/.test(production(read(path))));
  assert.deepEqual(deaf, []);
  const scale = production(read(`${ui}/scale.rs`));
  assert.match(scale, /caption_buttons::set_desktop_layout\(\s*cx\.button_layout\(\)\s*\)/, "scale::sync reads the desktop's button layout");
});

const rawPageTop = /\b(?:page|pane|viewport)\.y\s*\+\s*(?:(?:\w+::)*[A-Z][A-Z\d_]*\b|\d)/g;
const rawPageTopLines = (source) => {
  const code = production(source);
  return [...code.matchAll(rawPageTop)].map((match) => code.slice(0, match.index).split("\n").length);
};

test("page overlays measure their top from below the window buttons' corner plate", () => {
  const violations = rust(ui).flatMap((path) => rawPageTopLines(read(path)).map((line) => `${path}:${line}`));
  assert.deepEqual(violations, [], "anchor page-top overlays with caption_buttons::page_top_clear_of_corner or top_below_corner_plate");
});

test("the corner plate rule rejects the raw page-top anchors it targets", () => {
  assert.deepEqual(rawPageTopLines("fn bar() {\n    let top = page.y + FIND_TOP;\n}\n"), [2]);
  assert.deepEqual(rawPageTopLines(".top(px(self.page.y + panel::POPOVER_MARGIN))"), [1]);
  assert.deepEqual(rawPageTopLines(".top(px(pane.y + space::L))"), [1]);
  assert.deepEqual(rawPageTopLines(".top(px(page.y + 12.0))"), [1]);
  assert.deepEqual(rawPageTopLines("let edge = top_below_corner_plate(plate, left, width, page.y);\nedge + FIND_TOP"), []);
  assert.deepEqual(rawPageTopLines("page.y + page.h - space::S"), []);
  assert.deepEqual(rawPageTopLines("#[cfg(test)]\nmod tests {\n    fn probe() { page.y + 130.0; }\n}\n"), []);
});

function unbudgetedRows(source, horizontalByDefault = false) {
  const code = production(source).replace(/"(?:\\.|[^"\\])*"/g, '""');
  return [...code.matchAll(/\bdiv\(\)/g)].flatMap((match) => {
    let end = match.index + match[0].length;
    const methods = new Set();
    for (;;) {
      const method = /\s*\.(\w+)\(/y;
      method.lastIndex = end;
      const call = method.exec(code);
      if (!call) break;
      const args = expressionAt(code, method.lastIndex - 1);
      if (!args) break;
      methods.add(call[1]);
      end = method.lastIndex + args.length - 1;
    }
    const horizontal = methods.has("flex_row") ||
      (horizontalByDefault && methods.has("flex") && methods.has("children") && !methods.has("flex_col"));
    const bounded = ["w", "w_full", "max_w", "overflow_hidden", "overflow_x_hidden", "overflow_x_scroll"].some((name) => methods.has(name));
    return methods.has("flex_none") && horizontal && !bounded ? [code.slice(0, match.index).split("\n").length] : [];
  });
}

test("sidebar and toolbar rows reserve width or clip horizontal overflow", () => {
  const filesToCheck = [...rust(`${ui}/sidebar`), ...rust(`${ui}/content`)];
  const violations = filesToCheck.flatMap((path) => {
    const header = /\/(?:header|toolbar)\.rs$/.test(path);
    return unbudgetedRows(read(path), header).map((line) => `${path}:${line}`);
  });
  assert.deepEqual(violations, []);
});

const opaqueWhite = new RegExp(String.raw`^(?:(?:::)?gpui::)?(?:(?:Hsla::)?white\(\)|rgb\(\s*0x[fF]{6}\s*\)|rgba\(\s*0x[fF]{8}\s*\))(?:\.into\(\))?$`);
const surfaceCalls = /\.(?:bg|attach|set_background)\s*\(/g;
const rustLiterals = /\bb?r(#*)"[\s\S]*?"\1|b?"(?:\\.|[^"\\])*"|b?'(?:\\.|[^'\\\n])'/g;
const letHeads = /\blet\s+(?:mut\s+)?(\w+)\s*(?::[^=;]*)?=(?![=>])/g;
const assignments = /(?<![\w.:])(\w+)\s*=(?![=>])/g;

const maskLiterals = (code) => code.replace(rustLiterals, (token) => token.replace(/[^\n]/g, " "));

function topLevelArgs(call) {
  const args = [];
  let depth = 0;
  let from = 1;
  for (let at = 1; at < call.length - 1; at++) {
    if ("([{".includes(call[at])) depth++;
    else if (")]}".includes(call[at])) depth--;
    else if (call[at] === "," && depth === 0) {
      args.push(call.slice(from, at).trim());
      from = at + 1;
    }
  }
  args.push(call.slice(from, call.length - 1).trim());
  return args;
}

function valueAt(code, from) {
  let depth = 0;
  for (let at = from; at < code.length; at++) {
    if ("([{".includes(code[at])) depth++;
    else if (")]}".includes(code[at]) && --depth < 0) return code.slice(from, at).trim();
    else if (code[at] === ";" && depth === 0) return code.slice(from, at).trim();
  }
  return code.slice(from).trim();
}

function unthemedSurfaces(source) {
  const code = maskLiterals(production(source));
  const heads = [...code.matchAll(letHeads)].map((match) => ({ match, end: match.index + match[0].length }));
  const insideHead = (at) => heads.some(({ match, end }) => match.index <= at && at < end);
  const events = [
    ...heads.map(({ match, end }) => ({ at: match.index, kind: "let", name: match[1], value: valueAt(code, end) })),
    ...[...code.matchAll(assignments)].filter((match) => !insideHead(match.index))
      .map((match) => ({ at: match.index, kind: "assign", name: match[1], value: valueAt(code, match.index + match[0].length) })),
    ...[...code.matchAll(surfaceCalls)].map((match) => ({
      at: match.index,
      kind: "call",
      args: topLevelArgs(expressionAt(code, match.index + match[0].length - 1)),
    })),
    ...[...code.matchAll(/[{}]/g)].map((match) => ({ at: match.index, kind: match[0] })),
  ].sort((a, b) => a.at - b.at);
  const scopes = [new Map()];
  const holder = (name) => scopes.findLast((scope) => scope.has(name));
  const isWhite = (value) => opaqueWhite.test(value) || holder(value)?.get(value) === true;
  return events.flatMap((event) => {
    if (event.kind === "{") scopes.push(new Map());
    else if (event.kind === "}" && scopes.length > 1) scopes.pop();
    else if (event.kind === "let") scopes.at(-1).set(event.name, isWhite(event.value));
    else if (event.kind === "assign") {
      const scope = holder(event.name);
      const white = isWhite(event.value);
      if (scope && (white || scope === scopes.at(-1))) scope.set(event.name, white);
    }
    else if (event.kind === "call" && event.args.some(isWhite)) return [code.slice(0, event.at).split("\n").length];
    return [];
  });
}

test("popover and panel surfaces paint the theme, never a hard-coded white", () => {
  const filesToCheck = [...rust(`${ui}/popovers`), `${ui}/window/browser_window.rs`];
  const violations = filesToCheck.flatMap((path) => unthemedSurfaces(read(path)).map((line) => `${path}:${line}`));
  assert.deepEqual(violations, []);
});

test("hard-coded white surfaces are caught however they reach the paint call", () => {
  assert.deepEqual(unthemedSurfaces("div().size_full().bg(gpui::white()).children(body)"), [1]);
  assert.deepEqual(unthemedSurfaces("div()\n    .bg(\n        white(),\n    )"), [2]);
  assert.deepEqual(unthemedSurfaces("div().bg(rgb(0xFFFFFF))\ndiv().bg(gpui::rgba(0xffffffff))"), [1, 2]);
  assert.deepEqual(unthemedSurfaces("natives.attach(&slot, false, handle, gpui::white(), window, cx)"), [1]);
  assert.deepEqual(unthemedSurfaces("let background = gpui::white();\nnatives\n    .attach(&slot, false, handle, background, window, cx)"), [3]);
  assert.deepEqual(unthemedSurfaces("let fill: Hsla = white();\nview.set_background(fill, cx);"), [2]);
  assert.deepEqual(unthemedSurfaces("div().bg(Hsla::white())\ndiv().bg(gpui::Hsla::white().into())\nview.set_background(rgb(0xffffff).into(), cx);"), [1, 2, 3]);
  assert.deepEqual(unthemedSurfaces("div().bg(Hsla::white().opacity(0.15))"), []);
  assert.deepEqual(unthemedSurfaces("div().bg(rgba(0xFFFFFF))\ndiv().bg(rgb(0xffffff))\ndiv().bg(rgba(0xFFFFFFFF))"), [2, 3]);
  assert.deepEqual(unthemedSurfaces("let bg = gpui::white();\n{\n    let bg = p.card;\n    view.set_background(bg, cx);\n}\nview.set_background(bg, cx);"), [6]);
  assert.deepEqual(unthemedSurfaces("let sample = r#\"div().bg(gpui::white())\"#;\nlet note = \"natives.attach(&s, false, h, gpui::white(), w, cx)\";\ndiv().bg(p.card)"), []);
  assert.deepEqual(unthemedSurfaces("fn f() {\n    let bg = gpui::white();\n    let brace = '}';\n    let text = \"x\ny\";\n    view.set_background(bg, cx);\n}"), [6]);
  assert.deepEqual(unthemedSurfaces("let mut bg = gpui::white();\nbg = p.card;\nview.set_background(bg, cx);"), []);
  assert.deepEqual(unthemedSurfaces("let mut bg = p.card;\nif a == b {\n    bg = gpui::white();\n}\nview.set_background(bg, cx);"), [5]);
  assert.deepEqual(unthemedSurfaces("let mut bg = gpui::white();\nif dark {\n    bg = p.card;\n}\nview.set_background(bg, cx);"), [5]);
  assert.deepEqual(unthemedSurfaces("fn a() { let background = p.card; natives.attach(&t, false, h, background, w, cx); }\nfn b() { let background = gpui::white(); }\nfn c() { let background = p.card; natives.attach(&t, false, h, background, w, cx); }"), []);
  assert.deepEqual(unthemedSurfaces("let background = gpui::white();\nlet background = p.card;\nview.set_background(background, cx);"), []);
  assert.deepEqual(unthemedSurfaces("let body = {\n    let background = gpui::white();\n    natives.attach(&t, false, h, background, w, cx)\n};\nview.set_background(background, cx);"), [3]);
  assert.deepEqual(unthemedSurfaces("div().bg(p.card)\nnatives.attach(&slot, false, handle, self.look.p.card, window, cx)"), []);
  assert.deepEqual(unthemedSurfaces("Icon::new(glyph).color(if active { gpui::white() } else { p.icon })"), []);
  assert.deepEqual(unthemedSurfaces("div().bg(rgba(0xFFFFFF14))\ndiv().bg(blend(gpui::white(), p.card))"), []);
  assert.deepEqual(unthemedSurfaces("// div().bg(gpui::white())\n#[cfg(test)]\nmod tests {\n    fn t() { div().bg(gpui::white()); }\n}"), []);
});

const releaseSmoke = ".claude/skills/release/scripts";
const shell = (line) => line.replace(/(?:^|\s)#.*$/, "");
const scriptFiles = () => [
  ...files(".github/workflows", (path) => /\.ya?ml$/.test(path)),
  ...files(releaseSmoke, (path) => /(?:smoke|check)\.(?:mjs|sh)$/.test(path)),
  ...files("scripts", (path) => /(?:smoke|ux-invariants)(?:\.[^.]+)*\.(?:sh|mjs|py)$/.test(path) && !path.includes(".test.")),
];

function hiddenOpen(args) {
  const end = args.findIndex((arg) => arg === "--args" || arg === "--");
  const options = end === -1 ? args : args.slice(0, end);
  const background = options.filter((arg, i) => options[i - 1] === "--env" && arg.startsWith("ARDIA_BACKGROUND=")).at(-1);
  return background === "ARDIA_BACKGROUND=1" && options.some((arg) => /^-[a-z]*g[a-z]*$/.test(arg));
}

function unsafeLaunches(source) {
  const code = source.split("\n").map(shell).join("\n");
  const violations = new Set();
  const lineAt = (index) => code.slice(0, index).split("\n").length;
  for (const command of code.matchAll(/(?:[^;&|\n"'\\]|\\(?:\r?\n|.)|'[^']*'|"(?:\\[\s\S]|[^"\\])*")+/g)) {
    const joined = command[0].replace(/\\\r?\n/g, " ");
    const launch = /^\s*(?:run:\s+)?(?:env\s+)?(?:\/usr\/bin\/)?open(?=\s|$)/.exec(joined);
    if (!launch) continue;
    const args = [...joined.slice(launch[0].length).matchAll(/'([^']*)'|"((?:\\.|[^"\\])*)"|([^\s"']+)/g)]
      .map(([, single, double, plain]) => single ?? double ?? plain);
    if (!hiddenOpen(args)) violations.add(lineAt(command.index));
  }
  const scripted = withoutComments(code);
  const calls = /\b(?:execFile(?:Sync)?|spawn(?:Sync)?)\s*\(\s*(["'])(?:\/usr\/bin\/)?open\1\s*,/g;
  for (const call of scripted.matchAll(calls)) {
    const argv = /^\s*\[((?:[^[\]"']|"(?:(?:\\.)|[^"\\])*"|'(?:(?:\\.)|[^'\\])*')*)\]/.exec(scripted.slice(call.index + call[0].length))?.[1];
    const args = argv === undefined ? [] : [...argv.matchAll(/\s*(?:"((?:\\.|[^"\\])*)"|'((?:\\.|[^'\\])*)'|([^,"']+?))\s*(?:,|$)/g)]
      .map(([, double, single, plain]) => double ?? single ?? plain);
    if (!hiddenOpen(args)) violations.add(lineAt(call.index));
  }
  for (const [i, line] of code.split("\n").entries()) {
    const clipboard = /(?:^|[\s"'])(?:pbpaste|pbcopy|NSPasteboard\.general|kAXPasteboard)(?=$|[\s"'.])/.test(line);
    const profile = /(?:~|\$HOME|\$\{HOME\})\/Library\/(?:Application Support|Documents)\/(?:Ardia|Netnyahoo)(?=[/"'\s]|$)/.test(line);
    if (clipboard || profile) violations.add(i + 1);
  }
  return [...violations].sort((a, b) => a - b);
}

test("smoke scripts never launch in the foreground or touch live profiles or the pasteboard", () => {
  const violations = scriptFiles().flatMap((path) => unsafeLaunches(read(path)).map((line) => `${path}:${line}`));
  assert.deepEqual(violations, []);
});

function localPaths(source, path) {
  const repo = /(?:^|[\s"'=`(])((?:\.\/)?(?:scripts|\.github\/(?:workflows|release|actions)|\.claude\/skills)\/[\w./-]+\.(?:mjs|cjs|js|sh|ps1|py|swift|ya?ml|json|plist|html|png|svg|icns))(?=[\s"'\x60;),:|]|$)/gm;
  const paths = matches(source, repo);
  for (const action of matches(source, /\buses:\s*\.\/([^\s#"']+)/g)) {
    if (!action.endsWith(".yml") && !action.endsWith(".yaml")) {
      paths.push(existsSync(join(root, action, "action.yaml")) ? `${action}/action.yaml` : `${action}/action.yml`);
    } else {
      paths.push(action);
    }
  }
  if (!path.startsWith(".github/workflows/")) {
    paths.push(...matches(source, /(?:\bfrom\s+|\bnew URL\()"((?:\.\.\/|\.\/)[^"\n]+\.(?:mjs|js|swift|json|html|png|svg))"/g)
      .map((name) => posix.join(dirname(path), name)));
    paths.push(...matches(source, /\$\{?here\}?\/([\w./-]+\.(?:mjs|sh|py|swift|json|html|png|svg))(?=[\s"';)|]|$)/gm)
      .map((name) => posix.join(dirname(path), name)));
  }
  return paths;
}

test("workflow and smoke commands reference existing repository files", () => {
  const missing = scriptFiles().flatMap((path) => {
    const source = read(path).split("\n").map(shell).join("\n");
    return localPaths(source, path).filter((target) => !existsSync(join(root, target))).map((target) => `${path} → ${target}`);
  });
  assert.deepEqual([...new Set(missing)], []);
});

const editableTextFields = [
  /\bclass!\(\s*NSTextField\s*\)\s*,\s*(new|alloc|textFieldWithString)\b/g,
  /\bNSTextField::(new|alloc|textFieldWithString)\s*\(/g,
  /\[\s*NSTextField\s+(new|alloc|textFieldWithString)\b/g,
  /\bNSTextField\s*\(\s*(\)|frame\s*:|string\s*:)/g,
];
const singleLineSetting = /\b(?:setUsesSingleLineMode\s*[:(]|usesSingleLineMode\s*=[^=])/;
const scrollingSetting = /\b(?:setScrollable\s*[:(]|(?:isS|s)crollable\s*=[^=])/;
const readOnlySetting = /\b(?:setEditable\s*[:(]\s*(?:false|NO|Bool::NO)\b|(?:isE|e)ditable\s*=\s*(?:false|NO)\b)/;
const blankLiterals = (code) => code.replace(/\bb?r(#*)"[\s\S]*?"\1|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\\n])'/g,
  (token) => token.replace(/[^\n]/g, " "));

function enclosingBlock(blank, at) {
  let start = -1;
  for (let i = at - 1, depth = 0; i >= 0; i--) {
    if (blank[i] === "}") depth++;
    else if (blank[i] === "{" && depth-- === 0) { start = i; break; }
  }
  if (start < 0) return [0, blank.length];
  for (let i = start, depth = 0; i < blank.length; i++) {
    if (blank[i] === "{") depth++;
    else if (blank[i] === "}" && --depth === 0) return [start, i + 1];
  }
  return [start, blank.length];
}

function dynamicTextFields(code, blank) {
  const bound = new Set(matches(code, /\blet\s+(?:mut\s+)?(\w+)\s*(?::[^=;]+)?=\s*(?:[\w:]+::)?(?:class|get)\(\s*c"NSTextField"\s*\)/g));
  return [...bound].flatMap((name) =>
    [...blank.matchAll(new RegExp(`\\bmsg_send!\\[\\s*&?\\*?${name}\\s*,\\s*(new|alloc|textFieldWithString)\\b`, "g"))]);
}

function wrappingTextFields(source) {
  const code = withoutComments(source);
  const blank = blankLiterals(code);
  const constructions = [...editableTextFields.flatMap((pattern) => [...blank.matchAll(pattern)]), ...dynamicTextFields(code, blank)];
  return constructions.flatMap((match) => {
    const [from, to] = enclosingBlock(blank, match.index);
    const body = blank.slice(from, to);
    if (readOnlySetting.test(body)) return [];
    const missing = [
      ...(singleLineSetting.test(body) ? [] : ["usesSingleLineMode"]),
      ...(/^(?:textFieldWithString|string\s*:)/.test(match[1]) || scrollingSetting.test(body) ? [] : ["scrollable"]),
    ];
    return missing.length ? [{ line: code.slice(0, match.index).split("\n").length, missing }] : [];
  }).sort((a, b) => a.line - b.line);
}

test("editable AppKit text fields stay on one horizontally scrolling line", () => {
  const sources = execFileSync("git", ["ls-files", "-z", "--", "*.rs", "*.m", "*.mm", "*.swift"], { cwd: root, encoding: "utf8" })
    .split("\0").filter((path) => path && existsSync(join(root, path)));
  const offenders = sources.flatMap((path) => wrappingTextFields(read(path)).map(({ line, missing }) => `${path}:${line} needs ${missing.join(" + ")}`));
  assert.deepEqual(offenders, [], "build editable NSTextFields with textFieldWithString: and usesSingleLineMode = YES so long text scrolls instead of wrapping");
});

test("the text field rule rejects the wrapping prompt fields it targets", () => {
  const before8394 = "if (spec) {\n  NSTextField *text = [[NSTextField alloc] initWithFrame:NSMakeRect(0, 0, 260, 24)];\n  alert.accessoryView = text;\n}";
  const after8394 = "if (spec) {\n  NSTextField *text = [NSTextField textFieldWithString:value];\n  text.usesSingleLineMode = YES;\n}";
  const before8471 = "let field = request.map(|value| {\n    let field: Retained<AnyObject> = msg_send![objc2::class!(NSTextField), new];\n    let _: () = msg_send![&*field, setStringValue: &*ns(value)];\n    field\n});";
  const after8471 = "let field = request.map(|value| {\n    let field: Retained<AnyObject> =\n        msg_send![objc2::class!(NSTextField), textFieldWithString: &*ns(value)];\n    let _: () = msg_send![&*field, setUsesSingleLineMode: true];\n    field\n});";
  assert.deepEqual(wrappingTextFields(before8394), [{ line: 2, missing: ["usesSingleLineMode", "scrollable"] }]);
  assert.deepEqual(wrappingTextFields(after8394), []);
  assert.deepEqual(wrappingTextFields(before8471), [{ line: 2, missing: ["usesSingleLineMode", "scrollable"] }]);
  assert.deepEqual(wrappingTextFields(after8471), []);
  assert.deepEqual(wrappingTextFields("fn f() { let f = NSTextField::new(mtm); f.setUsesSingleLineMode(true); }"), [{ line: 1, missing: ["scrollable"] }]);
  assert.deepEqual(wrappingTextFields("fn f() { let f = NSTextField::new(mtm); f.setUsesSingleLineMode(true); f.cell().unwrap().setScrollable(true); }"), []);
  assert.deepEqual(wrappingTextFields("func make() {\n  let field = NSTextField(frame: .zero)\n}"), [{ line: 2, missing: ["usesSingleLineMode", "scrollable"] }]);
  assert.deepEqual(wrappingTextFields("func make() {\n  let field = NSTextField(string: url)\n  field.usesSingleLineMode = true\n}"), []);
  assert.deepEqual(wrappingTextFields("fn f() -> Option<()> {\n    let fields = class(c\"NSTextField\")?;\n    let field: Retained<AnyObject> = msg_send![fields, new];\n    None\n}"), [{ line: 3, missing: ["usesSingleLineMode", "scrollable"] }]);
  assert.deepEqual(wrappingTextFields("fn f() -> Option<()> {\n    let fields = AnyClass::get(c\"NSTextField\")?;\n    let field: Retained<AnyObject> = msg_send![fields, textFieldWithString: &*s];\n    let _: () = msg_send![&*field, setUsesSingleLineMode: true];\n    None\n}"), []);
  assert.deepEqual(wrappingTextFields("fn label() -> Option<()> {\n    let fields = class(c\"NSTextField\")?;\n    let field: Option<Retained<AnyObject>> = msg_send![fields, labelWithString: &*s];\n    None\n}"), []);
});

test("the text field rule ignores labels, read-only fields, comments and strings", () => {
  assert.deepEqual(wrappingTextFields("fn f() { let l: Retained<AnyObject> = msg_send![class!(NSTextField), labelWithString: &*s]; }"), []);
  assert.deepEqual(wrappingTextFields("{ NSTextField *l = [NSTextField labelWithString:@\"\"]; }"), []);
  assert.deepEqual(wrappingTextFields("{ NSTextField *t = [[NSTextField alloc] initWithFrame:r]; t.editable = NO; }"), []);
  assert.deepEqual(wrappingTextFields("{ /* [NSTextField new] */ let s = \"[NSTextField new]\"; }"), []);
  assert.deepEqual(wrappingTextFields("{ NSTextField *t = [NSTextField new]; /* t.usesSingleLineMode = YES; t.cell.scrollable = YES; */ }"), [{ line: 1, missing: ["usesSingleLineMode", "scrollable"] }]);
  assert.deepEqual(wrappingTextFields("{ NSTextField *t = [NSTextField textFieldWithString:v]; if (t.usesSingleLineMode == YES) {} }"), [{ line: 1, missing: ["usesSingleLineMode"] }]);
  assert.deepEqual(wrappingTextFields("{ { NSTextField *t = [NSTextField textFieldWithString:v]; } { other.usesSingleLineMode = YES; } }"), [{ line: 1, missing: ["usesSingleLineMode"] }]);
});

test("the lint rules reject the nightly regressions they target", () => {
  assert.deepEqual(threadTimers("std::thread::spawn(move || loop { std::thread::sleep(t); });"), [{ owner: "<module>", line: 1 }]);
  assert.deepEqual(threadTimers("thread::Builder::new().name(name).spawn(move || dispatch_once());"), []);
  assert.equal(threadSleeps("fn pause() { std::thread::sleep(t); }\nfn f() { std::thread::spawn(pause); }"), 1);
  assert.equal(threadSleeps("#[cfg(test)]\nmod tests;\nfn f() { std::thread::spawn(|| std::thread::sleep(t)); }"), 1);
  assert.equal(threadSleeps("#[cfg(test)]\nmod tests {\n    fn t() { let _ = \"}\"; }\n}\nfn pause() { std::thread::sleep(t); }\nfn f() { std::thread::spawn(pause); }"), 1);
  assert.equal(threadSleeps("fn f() { std::thread::spawn(g); }\n#[cfg(test)]\nmod tests {\n    fn t() { std::thread::sleep(t); }\n}"), 0);
  assert.equal(unbudgetedRows("div().flex().flex_row().flex_none().child(action),").length, 1);
  assert.equal(unbudgetedRows("div().flex_row().child(action).flex_none(),").length, 1);
  assert.equal(unbudgetedRows("div().flex().flex_none().children(actions),", true).length, 1);
  assert.equal(unbudgetedRows("div().flex_row().flex_none().max_w(width).child(action),").length, 0);
  assert.deepEqual(unsafeLaunches('open "$bundle"\npbpaste\nopen -ng --env ARDIA_BACKGROUND=1 "$bundle"'), [1, 2]);
  assert.deepEqual(localPaths('node scripts/missing.mjs\n"$here/gone.sh"', "scripts/release/smoke.sh"), ["scripts/missing.mjs", "scripts/release/gone.sh"]);
});

test("a worker with an ordinary while condition is detected", () => {
  assert.deepEqual(threadTimers("thread::spawn(move || { while running.load(Ordering::Relaxed) { poll_once(); } });"),
    [{ owner: "<module>", line: 1 }]);
  assert.deepEqual(threadTimers("thread::spawn(move || dispatch_once());"), []);
  assert.deepEqual(
    threadTimers("use std::{thread::sleep as pause, thread::spawn as start};\nfn f() { start(move || { pause(t); }); }"),
    [{ owner: "f", line: 2 }],
  );
  assert.deepEqual(
    threadTimers("use {crate::Settings, std::thread::{sleep as pause, spawn as start}};\nfn f() { start(move || { pause(t); }); }"),
    [{ owner: "f", line: 2 }],
  );
  assert.deepEqual(
    threadTimers("use {std::time::Duration, crate::thread::{sleep as pause, spawn as start}};\nfn f() { start(move || { pause(Duration::from_millis(1)); }); }"),
    [],
  );
  assert.deepEqual(
    threadTimers("use self::std::thread::{sleep as pause, spawn as start};\nfn f() { start(move || { pause(t); }); }"),
    [],
  );
  assert.deepEqual(
    threadTimers("use std::thread::{self as worker};\nfn f() { worker::spawn(move || { worker::sleep(t); }); }"),
    [{ owner: "f", line: 2 }],
  );
});

test("JavaScript open calls are checked across line boundaries", () => {
  assert.deepEqual(unsafeLaunches('const bundle = getBundle();\nspawn(\n  "open",\n  [bundle]\n);'), [2]);
  assert.deepEqual(unsafeLaunches('execFile(\n  "/usr/bin/open",\n  ["-g", "--env", "ARDIA_BACKGROUND=1", bundle]\n);'), []);
  assert.deepEqual(unsafeLaunches('spawn("open", ["-g", bundle]); spawn("other", ["--env", "ARDIA_BACKGROUND=1"]);'), [1]);
});

test("background mode belongs to the shell open command", () => {
  assert.deepEqual(unsafeLaunches('open -g "$bundle"\nARDIA_BACKGROUND=1'), [1]);
  assert.deepEqual(unsafeLaunches('open -g "$bundle"; ARDIA_BACKGROUND=1'), [1]);
  assert.deepEqual(unsafeLaunches('open -g "$bundle" --args --env ARDIA_BACKGROUND=1'), [1]);
  assert.deepEqual(unsafeLaunches('open -g -n \\\n  --env "ARDIA_BACKGROUND=1" "$bundle"'), []);
});

const tracked = (...paths) => execFileSync("git", ["ls-files", "-z", "--", ...paths], { cwd: root, encoding: "utf8", maxBuffer: 1 << 30 }).split("\0").filter(Boolean);
const wholesaleDeadCode = (text) => /#!\[\s*(?:allow|expect|cfg_attr\s*\([^\]]*?\b(?:allow|expect))\s*\([^)\]]*\bdead_code\b/.test(withoutComments(text));
const publicItem = /^[ \t]*pub(?:\((?:crate|super)\))?\s+(?:(?:const|async|unsafe)\s+)*(?:fn|struct|enum|const|static|type|trait)\s+([A-Za-z_]\w*)/gm;

function unnamedPublicItems(sources, corpus) {
  const uses = new Map();
  for (const text of corpus) for (const [word] of text.matchAll(/[A-Za-z_]\w*/g)) uses.set(word, (uses.get(word) ?? 0) + 1);
  const defined = sources.flatMap(([path, text]) => [...production(text).matchAll(publicItem)].map((match) => [path, match[1]]));
  const definitions = new Map();
  for (const [, name] of defined) definitions.set(name, (definitions.get(name) ?? 0) + 1);
  return defined.filter(([, name]) => (uses.get(name) ?? 0) <= definitions.get(name)).map(([path, name]) => `${path} ${name}`);
}

test("crate roots never allow dead code wholesale", () => {
  const roots = tracked("crates/*/src/lib.rs", "crates/*/src/main.rs");
  assert.ok(roots.includes("crates/ardia-app/src/lib.rs"), "cannot read the crate roots");
  assert.deepEqual(roots.filter((path) => wholesaleDeadCode(read(path))), [], "gate the platform-only items with #[cfg] instead");
});

test("every pub item in crates is named somewhere besides its own definition", () => {
  const sources = tracked("crates/*/src/*.rs", "crates/*/src/**/*.rs").map((path) => [path, read(path)]);
  const corpus = tracked("crates", "engine", "packages", "apps", "scripts", "third_party/gpui")
    .filter((path) => /\.(?:rs|mm|m|h|hh|c|cc|cpp|swift|kt|java|toml|json|ya?ml|js|cjs|mjs|ts|tsx|py|sh)$/.test(path) && existsSync(join(root, path)))
    .map(read);
  assert.deepEqual(unnamedPublicItems(sources, corpus), [], "delete each unused item, or use it");
});

test("the dead code rules reject the leftovers they target", () => {
  assert.ok(wholesaleDeadCode('#![cfg_attr(\n    not(target_os = "macos"),\n    allow(dead_code, unused_imports)\n)]\npub mod a;'));
  assert.ok(wholesaleDeadCode("#![allow(unused, dead_code)]"));
  assert.ok(wholesaleDeadCode("#![expect(dead_code)]"));
  assert.ok(!wholesaleDeadCode("#![cfg_attr(not(test), forbid(unsafe_code))]\n#[allow(dead_code)]\nfn f() {}"));
  const source = "pub fn used() {}\npub(crate) struct Unused;\n#[cfg(test)]\nmod tests {\n    pub fn helper() {}\n}\n";
  assert.deepEqual(unnamedPublicItems([["a.rs", source]], [source, "used();"]), ["a.rs Unused"]);
});
