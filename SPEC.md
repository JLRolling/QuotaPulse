# QuotaPulse — Specyfikacja Techniczna (Windows 11 Taskbar AI Monitor)

## 1. Cel i Filozofia Produktu
**QuotaPulse** to ultralekki, statyczny monitor limitów i uwagi agentów AI dla Windows 11, osadzony po **lewej stronie paska zadań** w stylu **Clear Glass (Transparent Acrylic)**.

Aplikacja celowo odrzuca przeładowane wykresy kosztów i burn-rate znane z narzędzi typu `Agent-Meter`. Dostarcza wyłącznie trzy kluczowe informacje w możliwie najczystszej formie:
1. **Ile limitu zużyto (`5h` + `7d`)** i kiedy następuje reset.
2. **Jakie narzędzia AI są zainstalowane na tym PC** (automatyczna detekcja, zero ręcznej konfiguracji pustych slotów).
3. **Czy któryś agent wymaga uwagi użytkownika (`Needs input`)** — z możliwością natychmiastowego przełączenia fokusu na jego okno jednym kliknięciem.

## 1.5. Referencje Wizualne UI (Wzorce dla AI)

Poniższe rendery definiują docelowy wygląd aplikacji. Implementacja frontendu (`src/`) oraz warstwa Win32/DWM (`win_theme.rs`, `win_taskbar.rs`) muszą wiernie odwzorować układ, proporcje, typografię (`Segoe UI Variable`) i statyczny charakter poniższych wzorców.

### Wzorzec główny (docelowy: podwójny mikro-pasek `5h` + `7d` na pasku i pełne limity w oknie)
![QuotaPulse — Finalny wzorzec UI Clear Glass](assets/ui_reference_final.jpg)

### Wzorzec pomocniczy (czytelność etykiety `Needs input` i proporcji szkła Clear Glass)
![QuotaPulse — Wariant Clear Glass z akcentem uwagi](assets/ui_reference_compact.jpg)

**Kluczowe detale z renderów do odwzorowania:**
* **Lewy dolny róg paska zadań (Pill):** przezroczysta kapsuła Clear Glass z krawędzią `1px`; brak nazw tekstowych aplikacji — wyłącznie ikona + główny procent (`5h`) + dwa ułożone jeden pod drugim cienkie paski (`2.5px` jasny kolor akcentu = `5h`, `1.5px` stonowany = `7d`) oraz mała statyczna kropka w prawym górnym rogu ikony przy `Needs input`.
* **Okno Flyout nad pillem:** przezroczysty panel Acrylic Clear Glass bez ciężkich kart wewnętrznych, nagłówek `QuotaPulse` + `N detected` + ikona koła zębatego, sekcje z ikoną i nazwą (`Claude`, `Antigravity` itd.), statyczny badge `Needs input` / `Idle`, płaskie paski `3px` z czasami resetu po prawej oraz stopka `Updated Xs ago`.

---

## 2. Wymagania Wizualne i UX (Windows 11 Clear Glass)
* **Pozycja:** lewy dolny róg paska zadań Windows 11 (strefa po lewej stronie wycentrowanych ikon paska zadań).
* **Materiał i motyw:** przezroczyste szkło **Clear Glass / Acrylic** (`DwmSetWindowAttribute` / `SetWindowCompositionAttribute`) z cienką 1px krawędzią spekularną.
* **Adaptacja do systemu:** automatyczne przejmowanie motywu Windows (**Jasny / Ciemny**) oraz **koloru akcentu systemu** (`Windows.UI.ViewManagement.UISettings` + nasłuch `ColorValuesChanged` / `WM_SETTINGCHANGE`).
* **Tryb w 100% statyczny:** brak animacji, brak pulsujących elementów, brak przejść dekoracyjnych i brak systemowych powiadomień Toast.
* **Widżet na pasku zadań (Pill):**
  * Wyłącznie **ikony wykrytych aplikacji AI** (bez nazw tekstowych), główna wartość procentowa okna `5h` oraz **podwójny cienki mikro-pasek** pod każdym wpisem:
    * górny pasek (`2.5px`, jasny kolor akcentu Windows): okno krótkie (`5h`),
    * dolny pasek (`1.5px`, stonowany kolor akcentu/szarości): okno tygodniowe (`7d`).
  * Statyczna, dyskretna kropka przy ikonie aplikacji, gdy jej stan to `Needs input`.
  * Automatyczne ukrywanie przy aktywnej aplikacji pełnoekranowej (gry, wideo) oraz obsługa wielu monitorów i skalowania DPI.
* **Okno Flyout (otwierane kliknięciem w pill):**
  * Nagłówek: `QuotaPulse`, licznik `N detected`, ikona ustawień (autostart, odświeżanie, włączanie/wyłączanie hooków).
  * Sekcje wyłącznie dla wykrytych narzędzi AI: **ikona + pełna nazwa**, statyczny status (`Needs input` / `Working` / `Idle`), paski `5h` i `7d` (dla Antigravity rozbicie na pule `Gemini 5h`, `Gemini 7d`, `Partner 7d`) wraz z czasem do resetu.
  * Kliknięcie w sekcję agenta ze statusem `Needs input` (lub dowolnego aktywnego) przenosi fokus do jego okna (`SetForegroundWindow`).
  * Stopka: czas ostatniej aktualizacji (`Updated Xs ago`).

---

## 3. Stos Technologiczny i 4-Warstwowa Architektura
**Workspace docelowy:** `C:\Users\jakub\.gemini\antigravity\scratch\rust-master-workspace\projects\quotapulse`
**Stos:** Rust + **Tauri v2** + **tauri-specta** (SSoT dla typów TS w `src/bindings.ts`) + TypeScript / czysty CSS (bez ciężkich frameworków UI) + `windows` crate (Win32 / WinRT `UISettings` / DWM).

```mermaid
flowchart TD
    subgraph L1["1. Config & Constants (src-tauri/src/config/)"]
        C1["constants.rs (progi, interwały, nazwy okien)"]
        C2["settings.rs (autostart, włączone hooki, persistencja JSON)"]
    end

    subgraph L2["2. Models & State (src-tauri/src/models/)"]
        M1["provider.rs (ProviderId, QuotaWindow, AgentAttentionState)"]
        M2["snapshot.rs (ProviderSnapshot, AppState, ThemeTokens)"]
    end

    subgraph L3["3. Pure Domain Logic (src-tauri/src/domain/)"]
        D1["detector.rs (reguły auto-detekcji 5 AI, testowalne przez trait FsProbe)"]
        D2["parser.rs (parsowanie rate_limits, agy usage JSON, logów JSONL)"]
        D3["attention.rs (maszyna stanów Idle / Working / NeedsInput + priorytety)"]
    end

    subgraph L4["4. I/O, OS Integration & UI (src-tauri/src/io/ + src/)"]
        I1["providers/ (claude.rs, antigravity.rs, codex.rs, gemini.rs, cursor.rs)"]
        I2["win_taskbar.rs (Shell_TrayWnd overlay, DPI, fullscreen hide, focus)"]
        I3["win_theme.rs (UISettings Light/Dark + Accent + Acrylic DWM)"]
        I4["autostart.rs (HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run)"]
        UI["Frontend Tauri v2 (pill.html + flyout.html + bindings.ts)"]
    end

    L1 --> L3
    L2 --> L3
    L3 --> L4
    I1 --> UI
    I2 --> UI
    I3 --> UI
```

---

## 4. Matryca Auto-Detekcji i Pozyskiwania Danych (5 Dostawców AI)

| Dostawca | Auto-detekcja (lokalna) | Źródło limitów (`5h` / `7d`) | Wykrywanie `Needs input` / `Working` / `Idle` | Fokus okna po kliknięciu |
| :--- | :--- | :--- | :--- | :--- |
| **Claude Code** | `claude.exe` w `PATH` / `%USERPROFILE%\.local\bin\claude.exe` lub katalog `~/.claude` | 1) Natywny hook `statusline` zapisujący `rate_limits` (`five_hour`, `seven_day`) do pliku stanu.<br>2) Fallback: lekki odczyt nagłówków API z użyciem OAuth `~/.claude/.credentials.json`. | **Hybrydowo:** instalowalny (za zgodą w ustawieniach, bezpieczny JSON merge z backupem) hook `Notification` + `Stop` w `~/.claude/settings.json` zapisujący zdarzenie do `%LOCALAPPDATA%\QuotaPulse\events\claude.json`. | Okno terminala / IDE uruchamiającego proces `claude.exe` (po PID rodzica). |
| **Antigravity** | Katalog `%USERPROFILE%\.gemini\antigravity` lub `agy` w `PATH` / proces Antigravity | 1) `agy usage --json` (gdy `agy` dostępne).<br>2) Fallback: pasywny odczyt lokalnego stanu / konfiguracji oraz liczników sesji w `brain/<cid>/.system_generated/logs/transcript.jsonl`. | **Pasywny watcher:** monitorowanie najnowszego `transcript.jsonl` / stanu aktywnej konwersacji (wykrycie otwartego `ask_question`, `RequestFeedback=true` lub zakończenia tury). | Główne okno procesu Antigravity (`FindWindow` / PID). |
| **Codex CLI** | `codex.exe` w `PATH` lub katalog `~/.codex` | Parsowanie lokalnego pliku stanu/sesji `~/.codex` (lub CLI jeśli zwraca rate-limit). | Pasywny watcher procesu `codex.exe` i świeżości zapisu logów sesji. | Okno terminala rodzica `codex.exe`. |
| **Gemini CLI** | `gemini.exe` / `gemini.cmd` w `PATH` lub katalog `~/.gemini` (z wyłączeniem samego Antigravity) | Pasywny odczyt lokalnych logów/sesji Gemini CLI (bez płatnych zapytań). | Pasywny watcher procesu i logów sesji. | Okno terminala rodzica. |
| **Cursor** | `%LOCALAPPDATA%\Programs\cursor\Cursor.exe` lub `%APPDATA%\Cursor` | Pasywny odczyt lokalnego `state.vscdb` (tryb `SQLITE_OPEN_READONLY`, zero blokowania zapisu). | Pasywny watcher aktywności procesu / zmian w bazie stanu. | Główne okno procesu `Cursor.exe`. |

> [!IMPORTANT]
> **Zasada Bezpieczeństwa i Prywatności:** Aplikacja nigdy nie wysyła tokenów ani logów użytkownika na zewnętrzne serwery stron trzecich. Pliki konfiguracji użytkownika (`~/.claude/settings.json`) mogą być modyfikowane wyłącznie po jawnej akcji użytkownika w oknie ustawień (z uprzednim backupem `.bak`). Wszystkie bazy SQLite i transkrypty otwierane są wyłącznie w trybie `READ_ONLY`.

---

## 5. Kontrakt Interfejsów (Tauri v2 + `tauri-specta`)
* Komendy IPC eksportowane do `src/bindings.ts`:
  * `get_snapshot() -> AppSnapshot` (wykryci dostawcy, okna limitów, status uwagi, timestamp).
  * `get_theme_tokens() -> ThemeTokens` (is_dark, accent_hex, accent_muted_hex, surface_tint).
  * `toggle_flyout()` / `hide_flyout()`.
  * `focus_provider_window(provider_id: ProviderId) -> Result<(), String>`.
  * `set_autostart(enabled: bool) -> Result<(), String>`.
  * `install_claude_hooks(enabled: bool) -> Result<(), String>`.
  * `refresh_now() -> AppSnapshot`.
* Zdarzenia push z backendu do frontendu:
  * `quotapulse://snapshot-updated`
  * `quotapulse://theme-changed`

---

## 6. Podział Ról i Współpraca z Claude Code (`ask-claude` / `claude_bridge.py`)
Projekt wykorzystuje hybrydowy potok **Antigravity (`rust-architect`) + Claude Code (`claude_bridge.py`)** z zachowaniem zasady **jednego piszącego naraz** (zero równoczesnych edycji tych samych plików):

1. **Antigravity (`rust-architect`) — Rdzeń Rust, Win32/DWM i TDD:**
   * Projektuje i implementuje warstwy `config/`, `models/`, `domain/` (TDD w `cargo nextest`), integrację z Windows 11 (`win_taskbar.rs`, `win_theme.rs`, `autostart.rs`), IPC `tauri-specta` (`src/bindings.ts`) oraz adaptery Antigravity/Codex/Gemini/Cursor.
2. **Claude Code — Realny wkład w implementację (`--mode delegate`, po zgodzie użytkownika) oraz recenzja kontradyktoryjna (`--mode review`):**
   * **Delegacja izolowanego modułu (`--mode delegate --confirm`):**
     * **Frontend Clear Glass UI (`projects/quotapulse/src/`):** odwzorowanie pixel-perfect statycznego UI z [ui_reference_final.jpg](assets/ui_reference_final.jpg) (czysty CSS/TS podpięty pod wygenerowane `src/bindings.ts`, obsługa dynamicznych zmiennych CSS z `ThemeTokens` dla Light/Dark i Windows Accent).
     * **Opcjonalnie adapter i hooki Claude Code (`src-tauri/src/io/providers/claude.rs`):** natywna znajomość formatów `statusline`, `Notification`/`Stop` i bezpiecznego merge'owania `~/.claude/settings.json`.
   * **Cross-Family Adversarial Review (`--mode review`, read-only, bez dodatkowej zgody):**
     * Przegląd kodu `unsafe` Win32/DWM (`win_taskbar.rs`, `win_theme.rs`) pod kątem wycieków uchwytów (`HWND`/`HMONITOR`), wyścigów DPI, blokowania Explorera oraz zgodności UI z renderami.
   * **Komenda wywołania mostu:**
     ```powershell
     python "C:\Users\jakub\.claude\scripts\claude_bridge.py" --mode review --project-dir "C:\Users\jakub\.gemini\antigravity\scratch\rust-master-workspace\projects\quotapulse" --prompt-file "<plik_promptu>"
     ```
     *(Dla trybu `delegate` wymagana jest uprzednia zgoda użytkownika przez `ask_question` i flaga `--confirm`; po zakończeniu Antigravity weryfikuje diff przez `cargo nextest`, `cargo clippy` i `tsc --noEmit`).*

---

## 7. Strategia Testowania (TDD) i Bramki Jakości
1. **Warstwa domenowa (`domain/`):** 100% testów jednostkowych TDD (`cargo nextest run`) pisanych przed implementacją:
   * Parsowanie przykładowych payloadów JSON z Claude `statusline` (`five_hour`, `seven_day`), `agy usage --json` (pule Gemini + Partner) oraz uszkodzonych/niepełnych plików (graceful degradation bez paniki).
   * Maszyna stanów `attention.rs` (przejścia `Idle -> Working -> NeedsInput -> Idle`, wygasanie starych zdarzeń TTL).
   * Auto-detekcja dostawców na wstrzykniętym mocku systemu plików (`FsProbe` trait).
   * Obliczanie współrzędnych pilla na lewym rogu paska zadań dla różnych DPI (`100%`, `125%`, `150%`, `200%`) i rozdzielczości.
2. **Bramki statyczne i bezpieczeństwa:**
   * `cargo fmt --check`
   * `cargo clippy --all-targets -- -D warnings`
   * `cargo nextest run`
   * `cargo audit` & `cargo deny check`
   * `tsc --noEmit` (frontend TS + wygenerowane `bindings.ts`)
   * Niezależny audyt offline przez MCP `ollama_audit_code`.

---

## 8. Kryteria Akceptacji (Definition of Done)
- [ ] Aplikacja buduje się jako lekka binarka Windows x64 (`cargo tauri build`) bez ostrzeżeń Clippy.
- [ ] Po uruchomieniu automatycznie wykrywa zainstalowane AI na PC i renderuje na lewym rogu paska zadań Clear Glass pill z samymi ikonami, procentem `5h` i podwójnym mikro-paskiem (`5h` + `7d`).
- [ ] Zmiana motywu Windows (Light/Dark) lub koloru akcentu natychmiast aktualizuje wygląd pilla i flyoutu bez restartu aplikacji.
- [ ] Kliknięcie w pill otwiera statyczny flyout z ikonami, nazwami, limitami `5h`/`7d`, czasami resetu i statusem `Needs input` / `Working` / `Idle`.
- [ ] Zdarzenie `Needs input` (np. z hooka Claude Code lub watchera Antigravity) zapala statyczną kropkę na ikonie na pasku, a kliknięcie w sekcję w oknie przenosi fokus na okno właściwego agenta.
- [ ] Aplikacja poprawnie ukrywa się podczas pełnoekranowych gier/wideo i obsługuje przełącznik autostartu Windows.
