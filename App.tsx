import { effect, mount, signal, Text, View, Scroll, Image, Overlay } from "nsh";
import { Input } from "nsh/base";
import { Window, currentWindow } from "nsh/desktop";
import { LocalSearchPC } from "localsearchpc-native";
import type { AppState, SearchResponse, SearchResult } from "./src/types";
import logo from "./assets/logo.png";

// ── Palette ──────────────────────────────────────────────────────────────────

const COLORS = {
  bg: "#0b0d11",
  sidebar: "#0e1116",
  panel: "#12161d",
  panel2: "#171c25",
  line: "rgba(255,255,255,0.07)",
  lineStrong: "rgba(255,255,255,0.13)",
  text: "#edf1f7",
  muted: "#98a3b3",
  faint: "#657080",
  accent: "#f0a45c",
  accent2: "#ffc07a",
  accentSoft: "rgba(240,164,92,0.12)",
  green: "#6fd3a2",
  danger: "#f07a7a",
};

// ── State ────────────────────────────────────────────────────────────────────

const appState = signal<AppState | null>(null);
const query = signal("");
const results = signal<SearchResult[]>([]);
const searchMode = signal("");
const tookMs = signal(0);
const searching = signal(false);
const settingsOpen = signal(false);
const toast = signal<string | null>(null);
let searchTimer: ReturnType<typeof setTimeout> | null = null;
let searchSeq = 0;
let toastTimer: ReturnType<typeof setTimeout> | null = null;
let prevModelState = "idle";

function showToast(message: string) {
  toast.set(message);
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(() => toast.set(null), 3800);
}

async function api<T>(route: string, body?: unknown): Promise<T> {
  const raw = await LocalSearchPC.request(route, body === undefined ? "" : JSON.stringify(body));
  const parsed = JSON.parse(raw);
  if (parsed && typeof parsed === "object" && parsed.ok === false && parsed.error) {
    throw new Error(parsed.error);
  }
  return parsed as T;
}

async function refreshState() {
  try {
    appState.set(await api<AppState>("/state"));
  } catch {
    // the next poll retries
  }
}

async function runSearch() {
  const value = query().trim();
  if (value.length < 2) {
    results.set([]);
    searchMode.set("");
    return;
  }
  const seq = ++searchSeq;
  searching.set(true);
  try {
    const response = await api<SearchResponse>("/search", { query: value });
    if (seq !== searchSeq) return;
    results.set(response.results);
    searchMode.set(response.mode);
    tookMs.set(response.tookMs);
  } catch (error) {
    if (seq === searchSeq) {
      results.set([]);
      showToast(error instanceof Error ? error.message : String(error));
    }
  } finally {
    if (seq === searchSeq) searching.set(false);
  }
}

function scheduleSearch(delay = 260) {
  if (searchTimer) clearTimeout(searchTimer);
  const value = query().trim();
  if (value.length < 2) {
    searchSeq++;
    results.set([]);
    searchMode.set("");
    return;
  }
  searchTimer = setTimeout(() => {
    searchTimer = null;
    runSearch();
  }, delay);
}

function formatCount(value: number, one: string, few: string, many: string): string {
  const abs = Math.abs(value) % 100;
  const last = abs % 10;
  if (abs > 10 && abs < 20) return many;
  if (last === 1) return one;
  if (last >= 2 && last <= 4) return few;
  return many;
}

function modeLabel(mode: string): string {
  if (mode === "hybrid") return "смысл + текст";
  if (mode === "semantic") return "по смыслу";
  if (mode === "lexical") return "по названию";
  if (mode === "filter") return "по типу файла";
  return "";
}

function fileBadge(ext: string): { label: string; color: string; background: string } {
  const value = ext.toLowerCase();
  if (value === "pdf") return { label: "PDF", color: "#ff9b9b", background: "rgba(240,122,122,0.12)" };
  if (value === "doc" || value === "docx") return { label: "DOC", color: "#8fb8ff", background: "rgba(110,160,255,0.12)" };
  if (["xls", "xlsx", "csv", "tsv"].includes(value)) return { label: "XLS", color: "#9fe08a", background: "rgba(140,220,110,0.11)" };
  if (["ppt", "pptx"].includes(value)) return { label: "PPT", color: "#8fb8ff", background: "rgba(110,160,255,0.12)" };
  if (["jpg", "jpeg", "png", "gif", "webp", "bmp", "svg", "heic", "avif"].includes(value)) return { label: "IMG", color: "#8fe3bd", background: "rgba(111,211,162,0.11)" };
  if (["mp4", "mkv", "avi", "mov", "webm", "m4v"].includes(value)) return { label: "VID", color: "#c9a7ff", background: "rgba(190,140,255,0.12)" };
  if (["mp3", "wav", "flac", "ogg", "m4a"].includes(value)) return { label: "AUD", color: "#c9a7ff", background: "rgba(190,140,255,0.12)" };
  if (["zip", "rar", "7z", "tar", "gz"].includes(value)) return { label: "ARC", color: "#cbd5e1", background: "rgba(255,255,255,0.055)" };
  if (["js", "ts", "tsx", "py", "rs", "go", "java", "c", "cpp", "cs", "json", "html", "css"].includes(value)) return { label: "CODE", color: "#c9a7ff", background: "rgba(190,140,255,0.12)" };
  if (value === "md" || value === "markdown") return { label: "MD", color: "#cbd5e1", background: "rgba(255,255,255,0.055)" };
  return { label: (value || "file").slice(0, 4).toUpperCase(), color: "#cbd5e1", background: "rgba(255,255,255,0.05)" };
}

function baseName(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] || path;
}

// ── Title bar ────────────────────────────────────────────────────────────────

function TitleBar() {
  const win = currentWindow();
  const bar = win.titleBar();
  const dotColor = () => {
    const model = appState()?.model;
    return model?.state === "ready"
      ? COLORS.green
      : model?.state === "error"
        ? COLORS.danger
        : COLORS.accent;
  };
  return (
    <View
      desktop={{ windowDrag: true }}
      style={{
        height: bar.height || 46,
        paddingLeft: 16,
        paddingRight: bar.right + 8,
        flexDirection: "row",
        alignItems: "center",
        gap: 10,
        backgroundColor: COLORS.sidebar,
        borderBottomWidth: 1,
        borderBottomColor: COLORS.line,
      }}
    >
      <Text style={{ color: COLORS.text, fontSize: 14, fontWeight: "600" }}>LocalSearchPC</Text>
      <Text style={{ color: COLORS.faint, fontSize: 9, letterSpacing: 0.8 }}>ПОИСК ПО КОМПЬЮТЕРУ</Text>
      <View style={{ flex: 1 }} />
      <View style={{ flexDirection: "row", alignItems: "center", gap: 7, marginRight: 6 }}>
        <View style={{ width: 7, height: 7, borderRadius: 4, backgroundColor: dotColor() }} />
        <Text style={{ color: COLORS.muted, fontSize: 11 }}>{appState()?.model.message ?? "Модель…"}</Text>
      </View>
      <View
        onPress={() => settingsOpen.set(true)}
        activeStyle={{ backgroundColor: "rgba(255,255,255,0.08)" }}
        style={{ paddingHorizontal: 10, paddingVertical: 5, borderRadius: 6 }}
      >
        <Text style={{ color: COLORS.faint, fontSize: 11.5 }}>Настройки</Text>
      </View>
    </View>
  );
}

// ── Sidebar ──────────────────────────────────────────────────────────────────

function Sidebar() {
  const state = () => appState();
  const folders = () => state()?.folders ?? [];
  const indexing = () => state()?.indexing;
  const busy = () => Boolean(indexing()?.running);
  const index = () => state()?.index;
  return (
    <View
      style={{
        width: 276,
        backgroundColor: COLORS.sidebar,
        borderRightWidth: 1,
        borderRightColor: COLORS.line,
        paddingLeft: 14,
        paddingRight: 14,
        paddingTop: 18,
        paddingBottom: 12,
        gap: 10,
      }}
    >
      <View style={{ flexDirection: "row", alignItems: "center", gap: 11 }}>
        <Image src={logo} style={{ width: 34, height: 34, borderRadius: 9 }} />
        <View style={{ gap: 2 }}>
          <Text style={{ color: COLORS.text, fontSize: 15, fontWeight: "600" }}>LocalSearchPC</Text>
          <Text style={{ color: COLORS.faint, fontSize: 9, letterSpacing: 0.8 }}>ПОИСК ПО КОМПЬЮТЕРУ</Text>
        </View>
      </View>

      <View style={{ flexDirection: "row", alignItems: "center", justifyContent: "space-between", marginTop: 10 }}>
        <Text style={{ color: COLORS.faint, fontSize: 10.5, letterSpacing: 1 }}>ПАПКИ ПОИСКА</Text>
        <View
          onPress={() => {
            api("/choose-folders").catch((error) => showToast(error instanceof Error ? error.message : String(error)));
          }}
          activeStyle={{ backgroundColor: "rgba(255,255,255,0.08)" }}
          style={{ width: 24, height: 24, borderRadius: 6, alignItems: "center", justifyContent: "center", cursor: "pointer" }}
        >
          <Text style={{ color: COLORS.muted, fontSize: 15 }}>{state()?.folderPicking ? "…" : "+"}</Text>
        </View>
      </View>

      <Scroll style={{ flex: 1 }}>
        <View style={{ gap: 2, paddingBottom: 8 }}>
          {folders().length === 0 ? (
            <Text style={{ color: COLORS.faint, fontSize: 12, lineHeight: 18 }}>
              Добавьте папки, чтобы LocalSearchPC мог искать по их содержимому.
            </Text>
          ) : (
            folders().map((folder) => (
              <View
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  gap: 9,
                  padding: 8,
                  borderRadius: 9,
                }}
              >
                <Text style={{ color: COLORS.muted, fontSize: 12.5, flexShrink: 1, numberOfLines: 1 }}>
                  {baseName(folder)}
                </Text>
                <View style={{ flex: 1 }} />
                <View
                  onPress={() => {
                    api("/remove-folder", { folderPath: folder })
                      .then(() => refreshState())
                      .catch((error) => showToast(error instanceof Error ? error.message : String(error)));
                  }}
                  activeStyle={{ backgroundColor: "rgba(240,122,122,0.13)" }}
                  style={{ width: 22, height: 22, borderRadius: 6, alignItems: "center", justifyContent: "center", cursor: "pointer" }}
                >
                  <Text style={{ color: COLORS.faint, fontSize: 12 }}>✕</Text>
                </View>
              </View>
            ))
          )}
        </View>
      </Scroll>

      <View
        style={{
          borderWidth: 1,
          borderColor: COLORS.line,
          borderRadius: 12,
          padding: 12,
          gap: 8,
          backgroundColor: "rgba(255,255,255,0.02)",
        }}
      >
        <View style={{ flexDirection: "row", alignItems: "center", justifyContent: "space-between" }}>
          <Text style={{ color: COLORS.muted, fontSize: 11.5, fontWeight: "600" }}>ИНДЕКС</Text>
          <Text
            style={{
              color: busy() ? COLORS.accent2 : (index()?.files ?? 0) > 0 ? COLORS.green : COLORS.faint,
              fontSize: 10,
              backgroundColor: busy()
                ? COLORS.accentSoft
                : (index()?.files ?? 0) > 0
                  ? "rgba(111,211,162,0.1)"
                  : "rgba(255,255,255,0.05)",
              paddingHorizontal: 7,
              paddingVertical: 3,
              borderRadius: 999,
              overflow: "hidden",
            }}
          >
            {busy() ? "ИДЁТ" : (index()?.files ?? 0) > 0 ? "ГОТОВ" : "—"}
          </Text>
        </View>
        {busy() ? (
          <View style={{ height: 4, borderRadius: 2, backgroundColor: "rgba(255,255,255,0.08)", overflow: "hidden" }}>
            <View
              style={{
                height: 4,
                borderRadius: 2,
                backgroundColor: COLORS.accent,
                width: `${Math.min(100, (((indexing()?.indexed ?? 0) + (indexing()?.skipped ?? 0)) / Math.max(1, indexing()?.total ?? 1)) * 100)}%`,
              }}
            />
          </View>
        ) : null}
        <Text style={{ color: COLORS.muted, fontSize: 11.5, lineHeight: 17, numberOfLines: 2 }}>
          {busy()
            ? indexing()?.phase === "scanning"
              ? `Сканирование · ${indexing()?.found ?? 0} ${formatCount(indexing()?.found ?? 0, "файл", "файла", "файлов")}`
              : `${indexing()?.message ?? "Индексация"} · ${(indexing()?.indexed ?? 0) + (indexing()?.skipped ?? 0)} из ${indexing()?.total ?? 0}`
            : (index()?.files ?? 0) > 0
              ? `${index()?.files} ${formatCount(index()?.files ?? 0, "файл", "файла", "файлов")} · ${index()?.chunks} ${formatCount(index()?.chunks ?? 0, "фрагмент", "фрагмента", "фрагментов")}`
              : "Пока пусто"}
        </Text>
        <View style={{ flexDirection: "row", gap: 4 }}>
          <View
            onPress={() => {
              if (busy()) {
                api("/cancel-index").catch(() => {});
              } else {
                api("/start-index", { force: false }).catch(() => {});
              }
            }}
            activeStyle={{ backgroundColor: "rgba(255,255,255,0.06)" }}
            style={{ paddingHorizontal: 6, paddingVertical: 5, borderRadius: 6, cursor: "pointer" }}
          >
            <Text style={{ color: COLORS.faint, fontSize: 11.5 }}>{busy() ? "Остановить" : "Обновить"}</Text>
          </View>
        </View>
      </View>

      <View style={{ flexDirection: "row", alignItems: "center", justifyContent: "space-between", marginTop: 4 }}>
        <Text style={{ color: COLORS.muted, fontSize: 11.5 }}>
          {state()?.model.state === "ready" ? "Модель готова" : state()?.model.message ?? "Модель…"}
        </Text>
        <View
          onPress={() => settingsOpen.set(true)}
          activeStyle={{ backgroundColor: "rgba(255,255,255,0.05)" }}
          style={{ paddingHorizontal: 6, paddingVertical: 5, borderRadius: 6, cursor: "pointer" }}
        >
          <Text style={{ color: COLORS.faint, fontSize: 11.5 }}>Настройки</Text>
        </View>
      </View>
    </View>
  );
}

// ── Results ──────────────────────────────────────────────────────────────────

function ResultRow(props: { result: SearchResult }) {
  const badge = fileBadge(props.result.ext);
  const lines = props.result.snippet.split("\n").filter((line) => line.length > 0);
  return (
    <View
      onPress={() => {
        api("/open-file", { filePath: props.result.path })
          .then((result) => {
            const open = result as { ok: boolean; error?: string };
            if (!open.ok && open.error) showToast(open.error);
          })
          .catch((error) => showToast(error instanceof Error ? error.message : String(error)));
      }}
      activeStyle={{ backgroundColor: "rgba(255,255,255,0.045)" }}
      style={{
        flexDirection: "row",
        alignItems: "flex-start",
        gap: 14,
        padding: 13,
        borderRadius: 14,
        borderWidth: 1,
        borderColor: "transparent",
        cursor: "pointer",
      }}
    >
      <View
        style={{
          width: 42,
          height: 42,
          borderRadius: 11,
          alignItems: "center",
          justifyContent: "center",
          backgroundColor: badge.background,
        }}
      >
        <Text style={{ color: badge.color, fontSize: 9.5, fontWeight: "700" }}>{badge.label}</Text>
      </View>
      <View style={{ flex: 1, minWidth: 0, gap: 4 }}>
        <View style={{ flexDirection: "row", alignItems: "baseline", gap: 10 }}>
          <Text style={{ color: COLORS.text, fontSize: 14, flexShrink: 1, numberOfLines: 1 }}>
            {props.result.name}
          </Text>
          <Text style={{ color: COLORS.faint, fontSize: 11, flex: 1, numberOfLines: 1 }}>
            {props.result.dir}
          </Text>
        </View>
        <View style={{ gap: 1 }}>
          {lines.slice(0, 2).map((line) => (
            <Text style={{ color: COLORS.muted, fontSize: 12.5, lineHeight: 19, numberOfLines: 1 }}>
              {line}
            </Text>
          ))}
        </View>
      </View>
      <View
        onPress={() => {
          api("/show-in-folder", { filePath: props.result.path }).catch(() => {});
        }}
        activeStyle={{ backgroundColor: "rgba(255,255,255,0.07)" }}
        style={{ width: 28, height: 28, borderRadius: 7, alignItems: "center", justifyContent: "center", marginTop: 7, cursor: "pointer" }}
      >
        <Text style={{ color: COLORS.faint, fontSize: 13 }}>📁</Text>
      </View>
    </View>
  );
}

function Results() {
  const list = () => results();
  const mode = () => searchMode();
  const label = () => modeLabel(mode());
  const busy = () => Boolean(appState()?.indexing.running);
  return (
    <View style={{ flex: 1, paddingLeft: 40, paddingRight: 40 }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: 8, paddingVertical: 8, paddingLeft: 4 }}>
        <Text style={{ color: COLORS.faint, fontSize: 11.5 }}>
          {`${results().length} ${formatCount(results().length, "результат", "результата", "результатов")} · ${tookMs()} мс`}
        </Text>
        {label() ? (
          <Text style={{ color: mode() === "lexical" ? COLORS.accent : COLORS.green, fontSize: 11.5 }}>{label()}</Text>
        ) : null}
        {busy() ? <Text style={{ color: COLORS.faint, fontSize: 11.5 }}>· индексация идёт</Text> : null}
      </View>
      <Scroll style={{ flex: 1 }}>
        <View style={{ gap: 4, paddingBottom: 24 }}>
          {list().map((result) => (
            <ResultRow result={result} />
          ))}
        </View>
      </Scroll>
    </View>
  );
}

function Welcome() {
  const chips = ["собака", "договор", "видео", "фото", "документы", "таблицы"];
  const hint = () => {
    const state = appState();
    if (!state || state.folders.length === 0) {
      return "Добавьте папки слева — индексация начнётся автоматически.";
    }
    if (state.index.files > 0) {
      return `В индексе ${state.index.files} ${formatCount(state.index.files, "файл", "файла", "файлов")}. Начните вводить запрос.`;
    }
    return "Индекс пока пуст — нажмите «Обновить» слева.";
  };
  return (
    <View style={{ flex: 1, alignItems: "center", justifyContent: "center", paddingHorizontal: 40, gap: 14 }}>
      <Image src={logo} style={{ width: 88, height: 88, borderRadius: 22 }} />
      <Text style={{ color: COLORS.text, fontSize: 34, fontWeight: "700" }}>Ищите по смыслу</Text>
      <Text style={{ color: COLORS.muted, fontSize: 14.5, lineHeight: 22, textAlign: "center", maxWidth: 520 }}>
        LocalSearchPC находит файлы по имени, описанию и содержимому: текст, документы, фото, аудио и видео. Всё работает локально — модель и индекс остаются на этом компьютере.
      </Text>
      <View style={{ flexDirection: "row", flexWrap: "wrap", justifyContent: "center", gap: 8, marginTop: 10 }}>
        {chips.map((chip) => (
          <View
            onPress={() => {
              query.set(chip);
              runSearch();
            }}
            activeStyle={{ backgroundColor: COLORS.accentSoft, borderColor: "rgba(240,164,92,0.38)" }}
            style={{
              borderWidth: 1,
              borderColor: COLORS.line,
              borderRadius: 999,
              paddingHorizontal: 13,
              paddingVertical: 7,
              backgroundColor: "rgba(255,255,255,0.025)",
              cursor: "pointer",
            }}
          >
            <Text style={{ color: COLORS.muted, fontSize: 12.5 }}>{chip}</Text>
          </View>
        ))}
      </View>
      <Text style={{ color: COLORS.faint, fontSize: 12, marginTop: 16 }}>{hint()}</Text>
    </View>
  );
}

// ── Search area ──────────────────────────────────────────────────────────────

function SearchArea() {
  return (
    <View style={{ paddingHorizontal: 40, paddingTop: 24, paddingBottom: 4 }}>
      <View
        style={{
          flexDirection: "row",
          alignItems: "center",
          gap: 12,
          height: 56,
          paddingHorizontal: 18,
          borderRadius: 16,
          borderWidth: 1,
          borderColor: query().length > 0 ? "rgba(240,164,92,0.38)" : COLORS.line,
          backgroundColor: COLORS.panel2,
        }}
      >
        <Text style={{ color: COLORS.faint, fontSize: 17 }}>⌕</Text>
        <Input
          value={query()}
          onChange={({ value }) => {
            query.set(value);
            scheduleSearch();
          }}
          onSubmit={() => {
            if (searchTimer) {
              clearTimeout(searchTimer);
              searchTimer = null;
            }
            runSearch();
          }}
          placeholder="Найти что угодно…"
          autoCorrect={false}
          autoCapitalize="none"
          returnKeyType="search"
          autoFocus
          style={{
            flex: 1,
            fontSize: 16,
            color: COLORS.text,
            placeholderColor: COLORS.faint,
            caretColor: COLORS.accent,
            selectionColor: "rgba(240,164,92,0.35)",
          }}
        />
        {searching() ? <Text style={{ color: COLORS.accent, fontSize: 12 }}>Ищу…</Text> : null}
        <Text
          style={{
            color: COLORS.faint,
            fontSize: 10.5,
            borderWidth: 1,
            borderColor: COLORS.line,
            borderRadius: 6,
            paddingHorizontal: 7,
            paddingVertical: 4,
          }}
        >
          Ctrl K
        </Text>
      </View>
    </View>
  );
}

// ── Settings modal ───────────────────────────────────────────────────────────

function SettingsModal() {
  const state = () => appState();
  const folders = () => state()?.folders ?? [];
  const index = () => state()?.index;
  const indexing = () => state()?.indexing;
  const busy = () => Boolean(indexing()?.running);
  return (
    <If when={settingsOpen()}>
      <Overlay style={{ position: "fixed", left: 0, right: 0, top: 0, bottom: 0 }}>
        <View
          onPress={() => settingsOpen.set(false)}
          style={{ position: "absolute", left: 0, right: 0, top: 0, bottom: 0, backgroundColor: "rgba(5,7,10,0.66)" }}
        />
        <View
          style={{
            position: "absolute",
            left: "10%",
            right: "10%",
            top: 60,
            bottom: 60,
            alignItems: "center",
            justifyContent: "center",
          }}
        >
          <View
            style={{
              width: 620,
              maxWidth: "100%",
              maxHeight: "100%",
              borderRadius: 18,
              borderWidth: 1,
              borderColor: COLORS.lineStrong,
              backgroundColor: COLORS.panel,
              paddingTop: 18,
              paddingBottom: 18,
              paddingLeft: 20,
              paddingRight: 20,
              gap: 14,
            }}
          >
            <View style={{ flexDirection: "row", alignItems: "center", justifyContent: "space-between" }}>
              <Text style={{ color: COLORS.text, fontSize: 16, fontWeight: "600" }}>Настройки</Text>
              <View
                onPress={() => settingsOpen.set(false)}
                activeStyle={{ backgroundColor: "rgba(255,255,255,0.08)" }}
                style={{ width: 26, height: 26, borderRadius: 7, alignItems: "center", justifyContent: "center", cursor: "pointer" }}
              >
                <Text style={{ color: COLORS.muted, fontSize: 13 }}>✕</Text>
              </View>
            </View>

            <View style={{ gap: 8 }}>
              <View style={{ flexDirection: "row", alignItems: "center", justifyContent: "space-between" }}>
                <Text style={{ color: COLORS.faint, fontSize: 11, letterSpacing: 1 }}>ПАПКИ</Text>
                <View
                  onPress={() => {
                    api("/choose-folders").catch(() => {});
                  }}
                  activeStyle={{ backgroundColor: "rgba(255,255,255,0.065)" }}
                  style={{ borderWidth: 1, borderColor: COLORS.line, borderRadius: 8, paddingHorizontal: 11, paddingVertical: 7, cursor: "pointer" }}
                >
                  <Text style={{ color: COLORS.muted, fontSize: 11.5 }}>
                    {state()?.folderPicking ? "Открыт диалог…" : "Добавить папку"}
                  </Text>
                </View>
              </View>
              {folders().length === 0 ? (
                <Text style={{ color: COLORS.muted, fontSize: 11.5 }}>Пока нет папок.</Text>
              ) : (
                folders().map((folder) => (
                  <View
                    style={{
                      flexDirection: "row",
                      alignItems: "center",
                      gap: 9,
                      padding: 9,
                      borderRadius: 9,
                      borderWidth: 1,
                      borderColor: COLORS.line,
                      backgroundColor: "rgba(255,255,255,0.02)",
                    }}
                  >
                    <Text style={{ color: COLORS.muted, fontSize: 12, flexShrink: 1, numberOfLines: 1 }}>
                      {folder}
                    </Text>
                    <View style={{ flex: 1 }} />
                    <View
                      onPress={() => {
                        api("/remove-folder", { folderPath: folder })
                          .then(() => refreshState())
                          .catch(() => {});
                      }}
                      activeStyle={{ backgroundColor: "rgba(240,122,122,0.13)" }}
                      style={{ width: 22, height: 22, borderRadius: 6, alignItems: "center", justifyContent: "center", cursor: "pointer" }}
                    >
                      <Text style={{ color: COLORS.faint, fontSize: 12 }}>✕</Text>
                    </View>
                  </View>
                ))
              )}
            </View>

            <View style={{ gap: 8 }}>
              <Text style={{ color: COLORS.faint, fontSize: 11, letterSpacing: 1 }}>ИНДЕКС</Text>
              <View style={{ flexDirection: "row", gap: 8 }}>
                {(
                  [
                    [String(index()?.files ?? 0), "файлов"],
                    [String(index()?.chunks ?? 0), "фрагментов"],
                    [`${((index()?.vectorBytes ?? 0) / (1024 * 1024)).toFixed(1)} МБ`, "на диске"],
                  ] as const
                ).map(([value, label]) => (
                  <View
                    style={{
                      flex: 1,
                      borderWidth: 1,
                      borderColor: COLORS.line,
                      borderRadius: 10,
                      padding: 11,
                      gap: 2,
                      backgroundColor: "rgba(255,255,255,0.022)",
                    }}
                  >
                    <Text style={{ color: COLORS.text, fontSize: 17, fontWeight: "600" }}>{value}</Text>
                    <Text style={{ color: COLORS.faint, fontSize: 10.5 }}>{label}</Text>
                  </View>
                ))}
              </View>
              <Text style={{ color: COLORS.muted, fontSize: 11.5 }}>
                {index()?.updatedAt
                  ? `Обновлён ${new Date(index()!.updatedAt!).toLocaleString("ru-RU", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" })}`
                  : "Индекс ещё не создан"}
              </Text>
              <View style={{ flexDirection: "row", gap: 6, flexWrap: "wrap" }}>
                {(
                  [
                    ["Переиндексировать", () => api("/start-index", { force: true }).catch(() => {})],
                    ["Очистить индекс", () => api("/clear-index").then(() => refreshState()).catch(() => {})],
                  ] as const
                ).map(([label, onPress]) => (
                  <View
                    onPress={() => {
                      if (busy()) {
                        showToast("Индексация уже идёт");
                        return;
                      }
                      onPress();
                    }}
                    activeStyle={{ backgroundColor: "rgba(255,255,255,0.065)" }}
                    style={{
                      borderWidth: 1,
                      borderColor: COLORS.line,
                      borderRadius: 8,
                      paddingHorizontal: 11,
                      paddingVertical: 7,
                      opacity: busy() ? 0.45 : 1,
                      cursor: "pointer",
                    }}
                  >
                    <Text style={{ color: COLORS.muted, fontSize: 11.5 }}>{label}</Text>
                  </View>
                ))}
              </View>
            </View>

            <View style={{ gap: 6 }}>
              <Text style={{ color: COLORS.faint, fontSize: 11, letterSpacing: 1 }}>МОДЕЛЬ</Text>
              <Text style={{ color: COLORS.muted, fontSize: 11.5, lineHeight: 17 }}>
                EmbeddingGemma 2 · 768 измерений · локально · {state()?.model.message ?? "—"}
              </Text>
              <View style={{ flexDirection: "row", gap: 6, flexWrap: "wrap" }}>
                {(
                  [
                    ["Открыть логи", () => api("/open-logs").catch(() => {})],
                    ["Папка данных", () => api("/open-data-dir").catch(() => {})],
                  ] as const
                ).map(([label, onPress]) => (
                  <View
                    onPress={onPress}
                    activeStyle={{ backgroundColor: "rgba(255,255,255,0.065)" }}
                    style={{ borderWidth: 1, borderColor: COLORS.line, borderRadius: 8, paddingHorizontal: 11, paddingVertical: 7, cursor: "pointer" }}
                  >
                    <Text style={{ color: COLORS.muted, fontSize: 11.5 }}>{label}</Text>
                  </View>
                ))}
              </View>
            </View>

            <Text style={{ color: COLORS.muted, fontSize: 11.5, lineHeight: 17 }}>
              Текст, PDF, DOCX, XLSX и PPTX индексируются по содержимому. Изображения, видео, аудио, архивы и другие
              файлы — по имени и метаданным. Для больших папок (например, «Загрузки») лучше выбирать нужные подпапки.
              Native Shell (Rust + Win32/Direct2D), libSQL FTS5, EmbeddingGemma 2.
            </Text>
          </View>
        </View>
      </Overlay>
    </If>
  );
}

// ── Toast ────────────────────────────────────────────────────────────────────

function ToastView() {
  return (
    <If when={toast()}>
      {(message) => (
        <Overlay style={{ position: "fixed", left: "25%", right: "25%", bottom: 24 }}>
          <View
            style={{
              borderRadius: 10,
              borderWidth: 1,
              borderColor: COLORS.lineStrong,
              backgroundColor: "#1a202a",
              paddingHorizontal: 15,
              paddingVertical: 10,
              alignItems: "center",
            }}
          >
            <Text style={{ color: COLORS.text, fontSize: 12.5 }}>{message()}</Text>
          </View>
        </Overlay>
      )}
    </If>
  );
}

// ── App ──────────────────────────────────────────────────────────────────────

function App() {
  return (
    <View style={{ flex: 1, flexDirection: "row", backgroundColor: COLORS.bg }}>
      <Sidebar />
      <View style={{ flex: 1, minWidth: 0 }}>
        <SearchArea />
        <If when={results().length > 0 || searchMode() !== ""} else={<Welcome />}>
          <Results />
        </If>
      </View>
      <SettingsModal />
      <ToastView />
    </View>
  );
}

refreshState();
setInterval(refreshState, 500);

effect(() => {
  const state = appState();
  const modelState = state?.model.state ?? "idle";
  if (modelState === "ready" && prevModelState !== "ready") {
    prevModelState = "ready";
    if (query().trim().length >= 2 && results().length === 0) runSearch();
  } else if (modelState !== "ready") {
    prevModelState = modelState;
  }
});

mount(() => (
  <Window id="main">
    <View style={{ flex: 1, backgroundColor: COLORS.bg }}>
      <TitleBar />
      <App />
    </View>
  </Window>
));


