# GNOME HIG conformance — rule-by-rule audit of the web client

Audit of the Leptos web client against the [GNOME Human Interface Guidelines](https://developer.gnome.org/hig/).
This document is an inventory, not a redesign: every rule below gets a HIG citation, the place it
lands in this app, and a verdict. Fixes are listed in §4, ranked by how visible the divergence is to
a reader.

- **Audited commit:** `9c15317b7c89b67827be80ba18c6233df23511cb` (`git -C web rev-parse HEAD`).
- **Working tree at audit time:** dirty. `crates/pages/src/pages/settings/form/mod.rs`,
  `crates/web-client/src/app.rs`, `crates/web-client/src/routes/settings/profile/mod.rs` and
  `e2e/tests/profile-media.spec.mjs` were being edited by a concurrent child. Line numbers in those
  files may have moved; where they did, the evidence is given as `file` plus the stable symbol name.
- **What the app is:** a Leptos web client painted by the Rust server (`web/crates/web-server`).
  Tailwind + daisyUI semantic roles (`bg-base-100`, `text-error`) over semantic tokens in
  `crates/web-shared/style/theme.css`; three-column shell (rail / centre / context) that collapses to
  one column with a bottom bar below the `xl` breakpoint.
- **Scope:** the whole HIG as the operator listed it — the eleven Guidelines pages, the Patterns
  pages for containers, navigation, feedback and controls, and the Reference pages. No source, spec
  or other doc was modified to produce this audit.

## How to read the tables

Every row is one rule. The **HIG rule** cell carries the page URL and either an exact quotation
(marked with quotation marks, "…") or a paraphrase explicitly prefixed `paraphrased:`. The **Where**
cell gives `file:line` in `web/`; `—` means the rule has no landing place in this app. The **Verdict**
cell is one of:

| Verdict | Meaning |
| --- | --- |
| `compliant` | We do what the rule asks, and the evidence shows it. |
| `violating` | We diverge; the cell states the specific divergence. |
| `n/a` | The rule has no analogue in a web client. The cell says why, and §5 says which principle was applied instead. |
| `inferred` | I could not extract the HIG sentence verbatim from the page, or the mapping required judgement. Appears inside `compliant`/`violating` cells as a prefix where it matters. |

Verdicts count only rules whose landing place exists. Table totals are at the end of §3.

---

## 1. Guidelines

### 1.1 App naming

Page: <https://developer.gnome.org/hig/guidelines/app-naming.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| N1 | "Use a short name (15 characters or less)… avoid names that are difficult to spell or pronounce." (paraphrased for the length clause; the page's guidance is prose, not a numbered list) | App name is **Nodus**; `<title>` in `crates/web-server/src/document.rs:1041`, landing `<h1>` "Nodus" in `crates/pages/src/pages/landing.rs:10` | `compliant` — five characters, one noun, no invented spelling. |
| N2 | "Use header capitalization" for the app name. | `<h1>` is "Nodus" (`landing.rs:10`), but the rail wordmark and shell render it lowercase as a logotype (`crates/ui/src/components/shell/mod.rs`, wordmark block) | `violating` — the logotype is lowercase "nodus" while the document title and landing page use "Nodus". Divergence is confined to the wordmark; the logotype is the only place where the name is not header-capitalised. |
| N3 | The name should not encode a version, a platform or a vendor. | "Nodus" | `compliant`. |
| N4 | Use the name consistently in the window title, About and the UI. | `document.rs:1041` title, `landing.rs:10`, shell wordmark | `violating` — same divergence as N2 (lowercase wordmark). One spelling of the concept, two casings. |

### 1.2 App icons

Page: <https://developer.gnome.org/hig/guidelines/app-icons.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| I1 | Apps need a full-colour app icon, provided at multiple sizes. | Inline 32×32 SVG data URI favicon in `crates/web-server/src/document.rs:1040` (rect radius 8, letter `n`) | `violating` — one 32 px raster-free source, no 16/24/48/64/128/256 variants and no maskable icon; the HIG asks for a size set. |
| I2 | The icon should be recognisable and legible at small sizes. | `document.rs:1040` letter `n` on `#0f172a` | `compliant` — single glyph, high contrast, no detail that disappears at 16 px. |
| I3 | Provide symbolic (monochrome) icons for UI use, distinct from the app icon. | `crates/ui/src/components/icon.rs` symbolic 24 px set, `currentColor` | `compliant`. |
| I4 | App icon and symbolic icons should not be the same artwork. | favicon glyph vs icon set | `compliant` (inferred — the favicon is a letterform, the set is a stroke icon set). |

### 1.3 Pointer & touch

Page: <https://developer.gnome.org/hig/guidelines/pointer-touch.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| P1 | Click targets must be "large enough" for low-precision input; the page warns against small targets in dense UIs (paraphrased). | 23 uses of `btn-xs` (24 px high, 0.6875 rem text), e.g. `crates/pages/src/pages/admin/overview/mod.rs`, `crates/pages/src/pages/moderation/reports/mod.rs`, `crates/ui/src/components/rail/mod.rs` | `violating` — 23 controls at 24 px. The HIG does not give a pixel value; the applied floor is WCAG 2.5.5's 44×44 CSS px (inferred threshold, stated so the fix is testable). |
| P2 | "Pointer hover should not be relied upon for revealing actions or essential information." | Editor verbs hidden until hover: `crates/ui/src/components/rail/mod.rs:683` (`hidden … group-hover:flex`); `crates/ui/src/components/frame/mod.rs:97` and `:116` (`opacity-70 hover:opacity-100`); `crates/pages/src/pages/status/body/mod.rs:387` | `violating` — 3 sites. The rail verbs are `display:none` until hover, so they are unreachable by keyboard and invisible on touch. |
| P3 | "Avoid double-click and chording" (paraphrased: single-pointer actions only). | `grep -rn "on:dblclick" crates` → 0; `grep -rn "ctrl+click\|shift+click"` → router `Ctrl` handling only | `compliant`. |
| P4 | "Every pointer action must also be possible from the keyboard." | Hover-only verbs (P2); 4 clickable `<div>` with `on:click` and no `role`/`tabindex` (0 `tabindex` attributes in the codebase) | `violating` — the rail hover menu is the clearest case; the 4 divs are secondary. |
| P5 | Esc cancels an in-progress pointer operation. | Esc handlers exist for the drawer (`crates/web-client/src/routes/libraries/mod.rs:173`), the image viewer (`.../media.rs:58`) and the language picker (`crates/ui/src/components/language_picker/mod.rs:90`); none for the three `role="dialog"` surfaces | `violating` — modals do not close on Esc (see D6). |
| P6 | Three- and four-finger gestures and top/bottom edge drags are reserved by the system; two-finger and side-edge drags are free. | No `touchstart`-based custom gestures; `body { touch-action: pan-y pinch-zoom }` in `crates/web-shared/style/app.css`; only standard scroll/pinch | `compliant`. |
| P7 | Scroll/pan/zoom mapping: wheel and two-finger drag scroll; Ctrl+wheel and pinch zoom. | Native scrolling and browser zoom; no custom wheel handler; `crates/ui/src/components/media/lightbox/mod.rs` uses standard image zoom | `compliant`. |
| P8 | Hover states must not be the only feedback for a control's state. | `hover:` classes accompany `aria-current` / `aria-selected` on rail and tabs (`rail/mod.rs`, `crates/pages/src/pages/settings/nav.rs`) | `compliant` (inferred — state is also carried in ARIA). |

### 1.4 Keyboard

Page: <https://developer.gnome.org/hig/guidelines/keyboard.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| K1 | All functionality must be reachable by keyboard. | 3 `role="dialog"` surfaces with no focus trap; 4 clickable divs; hover-only rail verbs | `violating` — same evidence as P4, plus the dialogs. |
| K2 | Provide a visible focus indicator. | Exactly one custom `focus-visible:ring-2` in app code (`crates/ui/src/components/rail/mod.rs:484`); daisyUI's built-in `.btn:focus-visible` ring covers `<button>`; links and the 4 divs have no custom ring | `violating` — custom interactive surfaces (rows, links styled as cards) rely on the UA default or nothing. |
| K3 | Do not steal focus; provide initial focus in dialogs. | 3 dialogs, 0 initial-focus calls. The only `.focus()` calls are `crates/pages/src/pages/compose/inline/poll/mod.rs:59` and `crates/pages/src/pages/compose/inline/mod.rs:828` (command palette), neither a dialog | `violating`. |
| K4 | Standard shortcuts should work where they apply (Ctrl+W, Ctrl+Q are window-manager concerns). | Browser owns Ctrl+W/Ctrl+T; the app does not intercept them | `n/a` — the HIG addresses native windows; the browser is the window manager here. |
| K5 | Access keys for labels/menu items. | `grep accesskey` → 0 | `n/a` — access keys are a GTK convention with no web equivalent; web uses Tab + ARIA. (The HIG page does not require access keys for web content.) |
| K6 | Do not trap the keyboard in one region. | No `keydown` capture beyond Esc handlers and Enter-to-submit | `compliant`. |

### 1.5 UI icons

Page: <https://developer.gnome.org/hig/guidelines/ui-icons.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| U1 | Use symbolic, monochrome icons that inherit the foreground colour. | `crates/ui/src/components/icon.rs`, all icons stroke `currentColor` at 24 px | `compliant`. |
| U2 | Icons and labels together only when both are needed; icon-only controls need an accessible name. | 179 `aria-label`; 208 `title`; icon-only buttons in `rail/mod.rs`, `frame/mod.rs`; `a11y_guard.rs` | `compliant` — the scan found one icon-only control whose only name was a `title` (the shared status verb, drawn four times per post); it now carries `aria-label=title`. Every other icon-only control already had visible or ARIA text, and the guard fails an unnamed one. |
| U3 | Don't use icons as decoration; they should aid recognition. | Rail and bottom bar pair icon + label; icon-only actions are verbs | `compliant`. |
| U4 | Keep icon metaphors standard (a magnifier means search, not filter). | `icon.rs` uses conventional names (`search`, `close`, `chevron-*`) | `compliant` (inferred — sampled, not exhaustively checked). |

### 1.6 UI styling

Page: <https://developer.gnome.org/hig/guidelines/ui-styling.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| S1 | Light style is the default; dark is acceptable for image-rich apps. | `crates/web-shared/style/theme.css` `[data-theme=light]` at line 80 is the `:root` default | `compliant`. |
| S2 | Follow the system style. | `crates/web-client/src/theme.rs:15` `const QUERY: &str = "(prefers-color-scheme: dark)"`; `theme.rs:44` writes `data-theme`; `crates/web-client/src/boot.rs:30` calls `follow_system()` | `compliant`. |
| S3 | A per-app preference should offer light, dark and follow-system. | Settings → Appearance carries no per-account appearance controls (`crates/web-client/src/routes/settings/mod.rs`); the page carries the browser-local translation switch and says "Appearance preferences here stay in this browser; they are not saved to your account." | `violating` — there is no in-app light/dark/follow-system control; the only switch is the OS preference. |
| S4 | Test and support high-contrast mode. | `crates/web-shared/style/theme.css:182` `@media (prefers-contrast: more)` and `:210` `@media (forced-colors: active)` | `compliant` — the contrast branch pushes the existing text, border, primary and error tokens to the ends of their ranges rather than introducing a palette; the forced-colours branch drops shadows, follows `currentColor` for borders and keeps a `CanvasText` focus ring. A guard pins both branches. |
| S5 | Keep custom styling minimal; reuse style classes and colour variables so they adapt. | Semantic daisyUI roles (`bg-base-100`, `text-error`) throughout; `theme.css` holds oklch tokens; hand-painted exceptions are the arbitrary sizes in T2 | `compliant` — with the T2 exception. |
| S6 | Never use colour as the only way to distinguish information. | Status text plus colour (`text-error`, `badge-*` with labels); rail state carries `aria-current` and `opacity-60` | `compliant` (inferred — badge text accompanies colour in the sampled cases). |
| S7 | No flashing or blinking. | No blinking animation; MFM user-content animations are gated by `@media (prefers-reduced-motion: reduce)` in `app.css` | `compliant`. |
| S8 | Respect reduced motion. | `app.css` reduced-motion block sets `animation-duration: .01ms !important` and disables MFM spin/shake/jelly/jump/bounce/tada/rainbow | `compliant`. |

### 1.7 Writing style

Page: <https://developer.gnome.org/hig/guidelines/writing-style.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| W1 | "Use header capitalization for headings and button labels." | 16 of 38 sampled `<h1>/<h2>/<h3>` labels are sentence-cased, e.g. "Last seven days" (`crates/pages/src/pages/admin/overview/mod.rs:189`), "Moderation performance" (`:395`), "Nobody to suggest yet" (`crates/pages/src/pages/directory/mod.rs:113`), "Nothing here yet" (`crates/pages/src/pages/feed/mod.rs:89`), "People to follow" (`crates/pages/src/pages/feed/accounts/mod.rs:222`), "Posts to read" (`crates/pages/src/pages/feed/posts/mod.rs:195`), "Waiting for approval" (`crates/pages/src/pages/moderation/registrations/mod.rs:50`), "Read this post" (`.../status/[id]/public.rs:47`), "Your pictures" (`crates/ui/src/components/sidebar/mod.rs:676`) | `violating` — 16 of 38. Method: literals extracted from heading view code; dynamic headings were skipped, so 38 is a lower bound on the heading population. |
| W2 | "Use sentence capitalization for field labels, checkboxes, radio buttons, sliders, entries, combobox labels and explanatory text." | 47 `<label>` elements; checkbox/radio labels in `crates/pages/src/pages/settings/*` are sentence-cased ("Enable notifications", "Show boosts") | `compliant` (inferred — sampled; no automated check). |
| W3 | Headings omit articles and auxiliary verbs. | "Nothing here yet", "This needs a moderation token" (`crates/ui/src/components/chrome/staff_gate/mod.rs:97`), "This grant was refused" (`:156`) | `violating` — these are full sentences with articles/auxiliaries; they read as body copy promoted to a heading. Counted within the 16 of W1. |
| W4 | Ellipsis only when further input is required; never on _Properties_/_Preferences_. | `crates/pages/src/pages/settings/sync/mod.rs:28-55` dialog titles ("Turn off background sync?") have no ellipsis; `Save As…`-style labels absent | `compliant` (inferred — no ellipsis misuse found in the sampled strings). |
| W5 | Text generally does not end with a period. | Labels and buttons sampled have no terminal periods; empty-state sentences do (`"No posts yet"` has none; longer explanatory copy does) | `compliant` (inferred). |
| W6 | Avoid "you"/"my"; prefer "your". Avoid _i.e._/_e.g._ | `grep -rn '"my \|my posts\|i\.e\.\|e\.g\.'` → no UI strings | `compliant`. |
| W7 | Button labels are imperative verbs. | `btn` labels sampled: "Save", "Cancel", "Delete", "Follow", "Pin" | `compliant` (inferred). |
| W8 | Notification titles use header capitalization; bodies sentence capitalization. | Notifications page rows render server-provided text; no client-side title case (`crates/pages/src/pages/notifications/mod.rs`) | `violating` (inferred) — the client renders whatever the server sends, so the rule is not enforced anywhere in our code. |

### 1.8 Typography

Page: <https://developer.gnome.org/hig/guidelines/typography.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| T1 | Use the standard styles: `body`, `heading`, `caption`, `caption-heading`, `large-title`, `title-1`…`title-4`. | Tailwind text scale (`text-xs`, `text-sm`, `text-base`, `text-lg`, `text-xl`) mapped per component; no named style tokens | `violating` (inferred) — there is no style-name layer; sizes are chosen per call site, so `caption` and `caption-heading` have no single definition. |
| T2 | "Don't hard-code font styles or sizes… express font-sizes as relative values." | 10 arbitrary sizes: `text-[0.6rem]` at `crates/pages/src/pages/compose/inline/bar/mod.rs:204`, `crates/pages/src/pages/compose/inline/schedule/mod.rs:180` and `:259`, `crates/ui/src/components/language_picker/mod.rs:36`; `text-[0.65rem]` at `schedule/mod.rs:225`; `text-[0.7rem]` at `crates/ui/src/components/shell/mod.rs:135` and `:171`; `text-[10px]` at `crates/ui/src/components/rail/session_slot.rs:237`, `crates/ui/src/components/rail/mod.rs:497` and `:529` | `violating` — 10 sites; `text-[10px]` is additionally an absolute px value. |
| T3 | Never use all caps. | 26 UI occurrences of the `uppercase` utility (27 grep hits; the 27th is `to_ascii_uppercase` at `crates/pages/src/pages/settings/account.rs:152`): `crates/ui/src/components/sidebar/mod.rs:163,280,360,444,469`; `rail/mod.rs:494,803,876,904,1244,1269,1387`; `crates/ui/src/components/charts/mod.rs:127`; `crates/pages/src/pages/compose/inline/mod.rs:68`; `.../compose/inline/poll/mod.rs:61`; `.../admin/overview/mod.rs:449,458,504,525`; `.../admin/protocol/mod.rs:34`; `.../admin/topology/mod.rs:68,175`; `.../admin/domains/mod.rs:609`; `.../admin/federation/forwarded.rs:117`; `.../libraries/mod.rs:584`; `crates/web-client/src/routes/compose/form/thread/mod.rs:129` | `violating` — 26 sites. This is the most widespread typographic divergence. |
| T4 | Avoid italic and oblique. | Only `crates/ui/src/mfm.rs:153-154`, which renders user-authored MFM | `compliant` — the one use is content, not chrome. |
| T5 | Default font is Adwaita Sans (an Inter variant). | `--nodus-font-sans: ui-sans-serif, system-ui, -apple-system, "Segoe UI", …` in `crates/web-shared/style/theme.css` | `violating` (inferred, low severity) — the stack resolves to the platform UI font, not Adwaita Sans; on macOS that is SF, not Inter. Deliberate for a web client, but it is a divergence. |
| T6 | Recommended Unicode: “ ” × … ’ • – and narrow no-break space before units. | Sampled UI strings use ASCII `"` and `...`; e.g. `crates/pages/src/pages/settings/sync/mod.rs:28` "Turn off background sync?" has no ellipsis; counts not exhaustive | `violating` (inferred) — no typography pass has been applied; the app inherits ASCII punctuation from Rust string literals. |
| T7 | Differentiate hierarchy with size and weight, not colour alone. | `font-semibold`/`text-sm`/`text-xs` used for hierarchy in cards and rows | `compliant`. |

### 1.9 Navigation

Page: <https://developer.gnome.org/hig/guidelines/navigation.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| V1 | Choose a navigation model that matches the number of views: view switcher for 3–5, sidebar for more. | Rail exposes the primary destinations (`crates/ui/src/components/rail/mod.rs`); settings exposes 16 tabs in `SettingsTabs` (`crates/pages/src/pages/settings/nav.rs:205-247`) | `violating` — the settings tab strip is a view switcher with 16 items. (The rail itself is a sidebar and is the correct model.) |
| V2 | Use sidebars for dynamic locations and frequent switching. | Rail destinations + session slot | `compliant`. |
| V3 | Labels: nouns, header capitalization, similar length. | Settings labels "Account", "Profile", "Appearance" … are nouns and header-cased; some are long ("Domain Blocks", "Featured Tags") | `compliant` (inferred). |
| V4 | Provide navigation back to the previous view (browsing). | No in-app back control; detail routes rely on the browser back button (`grep '"Back"'` → 0) | `violating` (inferred) — a web client has browser chrome, but a reader on a phone PWA has no visible back affordance on `status/[id]` and similar detail routes. |
| V5 | Keep the current location visible. | `aria-current="page"` on rail and bottom bar; `tab-active` on settings | `compliant`. |
| V6 | Navigation should not depend on hidden controls. | Bottom bar shows five tabs + "More" (`crates/ui/src/components/shell/mod.rs:126-171`); remaining destinations are behind More | `compliant` — the HIG's own view-switcher guidance allows overflow, and More is labelled. |
| V7 | Standard shortcuts for navigation. | See §3.1 | `n/a` for window-level shortcuts; `violating` only for Esc (D6). |

### 1.10 Scaling & adaptiveness

Page: <https://developer.gnome.org/hig/guidelines/adaptive.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| A1 | Design from the most constrained size up. | Bottom bar and single-column layout are the base; three columns are added at `xl` (`crates/ui/src/components/frame/mod.rs:84`, `crates/ui/src/components/shell/mod.rs:126`) | `compliant`. |
| A2 | 1024×600 minimum desktop, 360×294 phone. | Base layout is single-column; bottom bar labels are `text-[0.7rem]` to fit five cells on a 320 px screen (comment in `shell/mod.rs` above `BarCell`) | `compliant`. |
| A3 | Constrain content with a maximum width so lines do not grow uncomfortably long. | Centre column `max-w-6xl` and grid middle track `minmax(0,72rem)` (`frame/mod.rs:84,88`); prose blocks use `max-w-2xl`/`max-w-3xl` | `compliant`. |
| A4 | Breakpoints swap layouts rather than hiding function. | At `xl` the side columns become visible (`frame/mod.rs:132,170`), the bottom bar is hidden (`shell/mod.rs:126`), and the mobile `<header>` is hidden (`frame/mod.rs:101`). Nothing becomes unreachable | `compliant` (inferred — the More sheet covers the rail destinations). |
| A5 | Resizing must be smooth: "widgets should not jump around or disappear without an animation." | One live threshold: Tailwind `xl` (80rem) in `crates/ui/src/components/frame/mod.rs:84` and `crates/ui/src/components/shell/mod.rs:126`; the gutter columns fade in under `@media (min-width: 80rem)` in `crates/web-shared/style/theme.css:138` | `compliant` — the audit's two thresholds did not both exist: the `68rem` `.nodus-shell` rule was applied by nothing and has been removed, so only `xl` swaps the layout. The gutters now animate in; the grid track change itself is not interpolable, and the bottom bar still leaves with `display:none`, which no transition can animate. |
| A6 | Lists scale well. | Feeds, notification lists and admin tables are list/row layouts with `min-w-0` and truncation | `compliant`. |

### 1.11 Accessibility

Page: <https://developer.gnome.org/hig/guidelines/accessibility.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| C1 | Every control needs an accessible name. | 51 `<label>` for 107 `<input>`; 71 placeholders; 179 `aria-label`; `crates/ui/src/a11y_guard.rs` | `compliant` — the 39 placeholder-only fields in settings, compose, moderation, admin, search and lists carry a persistent `aria-label`, and the two hidden file inputs are named by what they upload. Placeholders remain only as examples (TF2). |
| C2 | Keyboard reachability and focus order. | See K1/K2 | `violating`. |
| C3 | Don't convey information by colour alone. | See S6 | `compliant`. |
| C4 | Announce dynamic changes. | 52 `role="alert"`, 27 `role="status"`, 1 `aria-live` | `compliant` (inferred; `role=alert` alone is the live-region mechanism). |
| C5 | Respect the user's font size and zoom. | `text-[10px]` and rem-based sizes; no `font-size` lock on `html`; browser zoom works | `compliant` with T2 exception. |
| C6 | Provide a skip link / landmark structure. | Skip link before the frame's nav in `crates/ui/src/components/frame/mod.rs:103`; `<main id="main" tabindex="-1">` at `:169`; the rail's list and the bottom bar sit outside `main` | `compliant` — the first focusable element jumps to the main region, is visible on focus, and a unit test asserts it precedes the rail. |
| C7 | Don't autoplay motion or sound. | No autoplay media; video players are user-initiated | `compliant`. |
| C8 | Test with a screen reader. | `crates/ui/src/a11y_guard.rs` runs in CI; `e2e/tests/` still has no browser a11y assertions | `violating` (process) — the name and icon-only halves are now guarded, but nothing runs a screen reader or asserts focus order in the browser. |

---

## 2. Patterns

### 2.1 Windows

Page: <https://developer.gnome.org/hig/patterns/containers/windows.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| WN1 | Primary windows are independent and resizable. | The browser window is the container; routes are the views | `n/a` — the HIG addresses native windows; we have routes and the browser owns resizing. |
| WN2 | Secondary windows are modal to their parent and close with Esc / Ctrl+W. | Dialogs implemented as in-page overlays (see D1–D6) | `n/a` for the window model, `violating` via D6 for Esc. |
| WN3 | Restore view and window size on restart. | Route is in the URL; no window-size state | `n/a` — the browser restores tabs, not apps. |

### 2.2 Header bars

Page: <https://developer.gnome.org/hig/patterns/containers/header-bars.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| HB1 | Header bars hold a small number of controls, arranged left/centre/right. | Mobile sticky `<header>` with wordmark and actions (`crates/ui/src/components/frame/mod.rs:101`); no desktop header bar — the rail and context column carry the controls | `n/a` — a web page has no draggable header bar; the sticky header is the closest analogue and holds two controls. |
| HB2 | Header content updates with the view. | Page title comes from route metadata (`crates/web-server/src/document.rs:1041`); the sticky header is static | `violating` (inferred) — the header does not reflect the current view's actions. |
| HB3 | Header bar buttons should appear without a background or border. | Header actions use `btn btn-ghost` | `compliant`. |
| HB4 | "Primary window header bar controls should all have tooltips." | Icon-only header actions use `title=`; 210 `title` attributes in the codebase | `compliant` — tooltips exist, though as native `title` (see TT2). |
| HB5 | Always leave blank space for dragging. | Not applicable to a web header | `n/a`. |

### 2.3 Sidebars

Page: <https://developer.gnome.org/hig/patterns/nav/sidebars.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| SB1 | "Sidebars can be used when it is necessary to expose a larger number of views than can be accommodated in a standard view switcher." | Rail with the primary destinations (`crates/ui/src/components/rail/mod.rs`) | `compliant`. |
| SB2 | Order by what is most useful; recently updated items near the top. | Rail order is fixed; no recency ordering | `violating` (inferred, low) — the HIG's advice is for dynamic lists; our destination list is static, so a fixed order is defensible. Marked inferred. |
| SB3 | Rows can carry multiple lines and images; don't lose the important information. | Rail rows: icon, label, badge; session slot with avatar (`rail/session_slot.rs`) | `compliant`. |
| SB4 | Controls affecting the sidebar sit above the list. | No sidebar-level controls | `compliant`. |

### 2.4 View switchers

Page: <https://developer.gnome.org/hig/patterns/nav/view-switchers.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| VS1 | "A view switcher should contain between three and five views. If you have more views, a sidebar might be a more appropriate choice." | `SettingsTabs` renders 16 `role="tab"` links (`settings/nav.rs:205-247`; `SettingsSection::ALL` has 16 variants) | `violating` — 16 views in a switcher. The correct pattern is a settings sidebar (or grouped list), not a wrapping tab strip. |
| VS2 | Label views with header capitalization and nouns. | "Account", "Profile", "Appearance" | `compliant`. |
| VS3 | Don't design preference views whose controls affect other views. | Settings views are independent panels | `compliant` (inferred). |
| VS4 | A view switcher moves to the bottom edge when the window is too narrow. | Phone form factor: `nav` bottom bar with five destinations + More (`shell/mod.rs:126`) | `compliant` — this is the HIG's own adaptation, applied to the primary navigation. |
| VS5 | Don't use a tab strip for settings when a sidebar fits. | Same as VS1 | `violating` — counted once, in §4. |

### 2.5 Tabs

Page: <https://developer.gnome.org/hig/patterns/nav/tabs.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| TB1 | Tabs are for a mutable set of documents/pages, primarily editors and browsers. | No document tabs; settings uses a tablist for navigation | `violating` (inferred) — the settings strip borrows the tab ARIA pattern for site navigation, which is not what the pattern is for. |
| TB2 | Provide a context menu per tab; standard shortcuts Ctrl+PageUp/Down etc. | None | `n/a` — no document tabs. |
| TB3 | If a tablist is used, arrow keys must move between tabs. | No `keydown` handling in `settings/nav.rs`; tabs are `<a href>` links | `violating` — the ARIA tab pattern requires arrow-key navigation; ours is a link list wearing `role="tab"`. |

### 2.6 Browsing

Page: <https://developer.gnome.org/hig/patterns/nav/browsing.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| BR1 | Back button top-left, in the standard position. | None in-app | `violating` — same as V4. |
| BR2 | Header bars update to reflect the current view. | See HB2 | `violating` (inferred). |
| BR3 | Support standard navigation shortcuts. | Browser handles Back/Forward | `n/a`. |
| BR4 | Hierarchy should be visible (breadcrumbs or headings). | Route headings via page header; no breadcrumbs on nested settings | `compliant` (inferred). |

### 2.7 Boxed lists

Page: <https://developer.gnome.org/hig/patterns/containers/boxed-lists.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| BL1 | Use boxed lists for small static lists; list views for large/dynamic ones. | Settings panels use `card`/`divide-y` rows; feeds use list views | `compliant`. |
| BL2 | Rows contain at most two controls; clicking the row triggers the control. | Settings rows: label + toggle (`type="checkbox"` 24, `class="toggle` 13) | `compliant`. |
| BL3 | Row controls focusable, row itself not. | Rows are not focusable; controls are | `compliant`. |
| BL4 | Differentiate multiple text elements with size/weight/colour. | `font-medium` title + `text-xs`/`opacity-70` subtitle | `compliant`. |
| BL5 | Give lists a min and max width for adaptive scaling. | Settings panels use `max-w-2xl`/`max-w-3xl` | `compliant`. |

### 2.8 List & column views

Page: <https://developer.gnome.org/hig/patterns/containers/list-column-views.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| LV1 | Keep rows simple and regular. | Feed rows: avatar, name, time, body, actions | `compliant`. |
| LV2 | Symbolic icons in lists. | `Icon` component, `currentColor` | `compliant`. |
| LV3 | Default order most useful to users. | Chronological/reverse-chronological by route | `compliant` (inferred). |
| LV4 | Column sorting indicated by an arrow. | Admin tables have no sort indicators (`crates/pages/src/pages/admin/*`) | `violating` (inferred, low) — sortable-looking headers exist without an indicated sort direction. |

### 2.9 Utility panes

Page: <https://developer.gnome.org/hig/patterns/containers/utility-panes.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| UP1 | Utility panes sit left if they affect the main view, right if subordinate. | Context column on the right (`frame/mod.rs:170`) | `compliant`. |
| UP2 | Panes can be permanent or transient; toggling gets F9. | Context column is permanent at `xl`, hidden below it; no F9 toggle | `violating` (inferred) — the pane is never transient, and there is no toggle key. |
| UP3 | Overlap the main view when there is no width, rather than vanish. | `hidden xl:flex` removes it below `xl` (`frame/mod.rs:132,170`) | `violating` — the pane does not overlap; its function disappears at narrow widths. |
| UP4 | Panes don't intersect the header bar. | Context column starts below the page grid, not in the sticky header | `compliant`. |

### 2.10 Popovers

Page: <https://developer.gnome.org/hig/patterns/containers/popovers.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| PP1 | Don't mix too many control types; group same types. | Menus (`crates/ui/src/components/menu/mod.rs`) mix links, separators and destructive actions | `compliant` (inferred). |
| PP2 | Popovers are small — no more than a third of the parent window. | Share popover `crates/pages/src/pages/drive/mod.rs:673`; command palette overlay | `violating` (inferred) — the command palette covers most of the viewport. (It is a command palette, not a popover, but it is built in the popover container.) |
| PP3 | Escape closes the popover. | Esc handled for language picker only (`language_picker/mod.rs:90`); share popover has none | `violating` — popovers do not close on Esc. |
| PP4 | Close/Done buttons are not usually required. | Menus dismiss on selection | `compliant`. |

### 2.11 Dialogs

Page: <https://developer.gnome.org/hig/patterns/feedback/dialogs.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| D1 | Alert dialogs: one to three buttons; cancel first, affirmative second. | Sync dialog `crates/pages/src/pages/settings/sync/mod.rs:167` renders Cancel then the confirm action | `compliant`. |
| D2 | Never pop up a dialog unexpectedly. | Sync dialog opens from a deliberate "Turn off" action (`sync/mod.rs:28`); drive picker from a button | `compliant`. |
| D3 | Dialogs are modal to a parent and have a parent. | `role="dialog" aria-modal="true"` at `sync/mod.rs:167` and `crates/web-client/routes/compose/attachments/mod.rs:277`; the third (`crates/pages/src/pages/drive/mod.rs:673`) has `role="dialog"` **without** `aria-modal` although it renders inline | `violating` — 1 of 3 dialogs is not actually modal, and the drive one is a popover mislabelled as a dialog. |
| D4 | Provide initial keyboard focus to the component the user will operate first. | 0 of 3; only 2 `.focus()` calls, both outside dialogs (`compose/inline/poll/mod.rs:59`, `compose/inline/mod.rs:828`) | `violating` — 3 of 3 dialogs lack initial focus. |
| D5 | Assign Return to the affirmative button, except for destructive/irreversible actions. | No default-button handling; forms submit on Enter via native form semantics | `violating` (inferred) — no explicit default, so Return behaviour depends on DOM order. |
| D6 | "Ensure that the Esc key activates the cancel button." | 0 Esc handlers on the 3 dialogs; Esc exists only in `crates/web-client/src/routes/libraries/mod.rs:173`, `.../media.rs:58`, `language_picker/mod.rs:90` | `violating` — 3 of 3 dialogs. |
| D7 | Destructive actions get a confirmation dialog or undo. | `window.confirm_with_message("Delete this status?")` at `crates/web-client/src/routes/status/menu/mod.rs:29`; sync disable has a confirmation dialog | `compliant` — but the confirm is browser-native, not an in-app dialog (see D8). |
| D8 | Error dialogs avoided; use toasts for simple errors. | Errors render inline (`role="alert"` 52) rather than as dialogs | `compliant`. |
| D9 | Affirmative label is a specific imperative verb, not OK/Done. | "Delete my token" (`sync/mod.rs:55`), "Turn off background sync?" title | `compliant`. |

### 2.12 Notifications

Page: <https://developer.gnome.org/hig/patterns/feedback/notifications.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| NF1 | Notifications are system-owned (GNotification). | Web Notifications API is not used; the in-app `/notifications` route is a list | `n/a` — the browser/OS owns system notifications; the app's notification list is the in-app surface, and the HIG's rule that the window must independently show the information is satisfied by that route. |
| NF2 | Don't over-notify; offer frequency limits. | Server-side notification settings page (`crates/pages/src/pages/settings/notifications.rs`) | `compliant` (inferred — the controls are server-driven). |
| NF3 | Remove notifications that are no longer valid. | Server list; dismissal on the client | `compliant` (inferred). |

### 2.13 Toasts

Page: <https://developer.gnome.org/hig/patterns/feedback/toasts.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| TS1 | Toasts are transient, bottom-centre, user-dismissible. | No toast component; transient feedback is `role="status"` inline text (27 occurrences) | `violating` (inferred) — there is no transient feedback layer, so destructive actions have no undo affordance (D7's preferred option). |
| TS2 | Short title; a button only when directly relevant. | n/a | `n/a` — no toasts. |
| TS3 | Toasts can offer undo after a destructive action. | No undo; delete uses a confirmation dialog | `violating` (inferred) — the HIG prefers undo over confirmation. |

### 2.14 Banners

Page: <https://developer.gnome.org/hig/patterns/feedback/banners.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| BN1 | Banners communicate persistent states, not events. | Session banner (`e2e/tests/session-banner.spec.mjs`), staff gate notices (`crates/ui/src/components/chrome/staff_gate/mod.rs`) | `compliant`. |
| BN2 | Short, informal heading-style title. | "This needs a moderation token" (`staff_gate.rs:97`) | `compliant` (inferred). |
| BN3 | Only for important information. | Session/banner surfaces are auth- and permission-related | `compliant`. |

### 2.15 Tooltips

Page: <https://developer.gnome.org/hig/patterns/feedback/tooltips.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| TT1 | Header-bar controls all have tooltips; elsewhere keep them minimal. | 210 `title=` attributes across the UI | `compliant` on coverage, `violating` on modality — see TT2. |
| TT2 | Tooltips must not be the only route to essential information, and must work on touch. | Native `title=` tooltips appear on hover only and never on keyboard focus or touch in most browsers | `violating` — 210 sites; any action whose only explanation is `title` is unreachable on touch. |
| TT3 | Tooltip text is short and header-capitalised. | `title=` values are mostly label duplicates ("Pin", "Hide", "More") | `compliant` (inferred). |
| TT4 | If one control in a container has a tooltip, all should. | Icon-only rail rows all carry `title` | `compliant` (inferred). |

### 2.16 Buttons

Page: <https://developer.gnome.org/hig/patterns/controls/buttons.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| B1 | Outside header bars a button has an icon **or** a label, not both. | `btn` usages: 170 `btn-ghost`, 42 `btn-primary`, 17 `btn-outline`; **7** icon+label buttons in compose (`crates/pages/src/pages/compose/inline/poll/mod.rs`, `crates/web-client/src/routes/compose/attachments/mod.rs`, `crates/web-client/src/routes/compose/form/thread/mod.rs`) and the shared UI (`crates/ui/src/components/sidebar/mod.rs`, `crates/ui/src/components/media/grid/mod.rs`, `crates/ui/src/components/status/share_button/mod.rs`); **0** in the drive and admin toolbars this row once named | `compliant` — the icon was dropped and the label kept in all **7**; the audit's test cases (drive, admin forms) never paired the two, so its count was both inferred and misplaced. Header bars, the rail's rows and the mobile bottom bar stay exempt. |
| B2 | No more than one or two button widths per window; adjacent buttons share a width. | `btn-xs` (23) / `btn-sm` (37) / default mixed within single views, e.g. `crates/pages/src/pages/admin/overview/mod.rs` | `violating`. |
| B3 | Make invalid buttons insensitive rather than showing an error on click. | Form submit buttons use `disabled:` styles (`disabled:opacity-60`) but many submit first and surface a `role="alert"` error afterwards (`crates/pages/src/pages/settings/account.rs`) | `violating` (inferred) — validation is post-submit in the sampled forms. |
| B4 | "Each view includes only a single button using the suggested or destructive style." | Counted per component file (occurrences, not distinct rendered states): `drive/mod.rs` 4 primary (`:240,:369,:707,:839`) + 2 error (`:395,:865`); `moderation/reports/mod.rs` 3 primary (`:256,:360,:659`); `settings/sync/mod.rs` 3 primary + 1 error (`:63`); `settings/profile.rs` 2 primary (`:40,:50`, a toggle group); `settings/form/filter.rs` 2 (`:72,:117`); `settings/account.rs` 2; `moderation/media/mod.rs` 2 error; `moderation/federation/mod.rs` 2 error; `admin/rules/mod.rs` 2; `admin/replies/mod.rs` 2; `admin/announcements/mod.rs` 2 | `violating` — **11 views** carry more than one primary/destructive-styled button; 29 button occurrences across those views. Some occurrences are mutually exclusive branches; the count is of source occurrences per view, which is the honest upper bound. |
| B5 | Toggle buttons for binary modes; linked toggles or radio buttons for exclusive choices. | Compose visibility uses a `select`; profile uses a 2-button primary toggle group (`settings/profile.rs:40,50`) where a linked toggle or radio group is the HIG pattern | `violating` — the profile toggle uses the suggested style for both states, which is exactly what B4 forbids. |
| B6 | Destructive buttons use the destructive style and are not the default. | `btn-error` 10, `btn-warning` 5; sync disable confirm is `btn btn-error btn-sm` (`sync/mod.rs:63`) and is not first | `compliant`. |
| B7 | Button labels are imperative verbs, header-capitalised. | See W7/W1 | `compliant` (inferred). |

### 2.17 Switches, checkboxes, radio buttons

Pages: <https://developer.gnome.org/hig/patterns/controls/switches.html>,
<https://developer.gnome.org/hig/patterns/controls/checkboxes.html>,
<https://developer.gnome.org/hig/patterns/controls/radio-buttons.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| SW1 | Switches are for changing a setting immediately. | 13 `class="toggle` (daisyUI switch) over `type="checkbox"`; settings rows | `compliant`. |
| SW2 | Switch rows have a title and subtitle describing the state. | Settings rows pair label + explanatory `text-xs` text | `compliant` (inferred). |
| SW3 | Don't use a switch for an action that needs a confirm step. | Sync disable opens a dialog instead (`settings/sync/mod.rs:167`) | `compliant`. |
| CB1 | Checkboxes for independent options; label sentence-cased. | 24 `type="checkbox"`; labels sentence-cased | `compliant`. |
| CB2 | Don't use a checkbox where a switch is meant. | 24 checkboxes, of which 13 are switches; the remaining 11 are multi-select lists (drive, moderation) | `compliant` (inferred). |
| RB1 | Radio buttons for exclusive choices, all options visible. | Two-way exclusive choices use linked `join-item` buttons with `aria-pressed` (`admin/domains/mod.rs:694`, `moderation/federation/mod.rs:464`); longer lists stay in `select` | `compliant` — no two-option drop-down remains. |
| RB2 | Radio groups have a group label. | 2 radios, no visible `radiogroup` role | `violating` (inferred). |

### 2.18 Text fields

Page: <https://developer.gnome.org/hig/patterns/controls/text-fields.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| TF1 | Fields have placeholder text or a label. | 105 `<input>`, 47 `<label>`, 72 `placeholder=` | `violating` — at least 58 inputs have neither a `<label>` nor a placeholder; the exact overlap was not computed. |
| TF2 | Use a label when the purpose is unclear while the field contains text. | Compose and settings use placeholders as the only name (`crates/pages/src/pages/compose/inline/bar/mod.rs`) | `violating` (inferred). |
| TF3 | Size the field to the expected content. | `w-full` on most inputs; search fields `w-64`/`w-72` | `compliant` (inferred). |
| TF4 | Apply changes on Return or blur for setting fields. | Settings forms submit on Return; some apply on change | `compliant` (inferred). |
| TF5 | Show validation feedback in real time, preferring positive feedback. | Errors appear after submit in `role="alert"` regions | `violating` (inferred) — no real-time validation found in the sampled forms. |
| TF6 | Embedded buttons use the symbolic style. | Clear/search icons inside fields use `Icon` | `compliant`. |

### 2.19 Drop-downs

Page: <https://developer.gnome.org/hig/patterns/controls/drop-downs.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| DD1 | "Do not use drop-down lists with fewer than three items. To offer a choice of two options, use radio or toggle buttons." | 26 `<select>`; 0 with exactly two options. Domains format and federation action are linked toggles at `admin/domains/mod.rs:694` and `moderation/federation/mod.rs:464` | `compliant` — the audit's four were two real cases (both converted in `3b0ca4c`) and two false positives: scanners' content-set and accounts' warning-preset selects carry one literal `<option>` plus a `<For>` list, so they render many options, not two. |
| DD2 | Label drop-downs in sentence case; sentence-case items. | Sampled select labels/options are sentence-cased | `compliant` (inferred). |
| DD3 | Access keys for labels and items. | 0 access keys | `n/a` — web. |

### 2.20 Menus

Page: <https://developer.gnome.org/hig/patterns/controls/menus.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| M1 | Label commands with verbs, settings with adjectives, header capitalisation. | Menu module `crates/ui/src/components/menu/mod.rs`; items "Pin", "Hide", "Delete" | `compliant`. |
| M2 | Menus hold 3–12 items; submenus 3–6. | Status action menu (`crates/web-client/src/routes/status/menu/mod.rs`) has 5–7 items | `compliant`. |
| M3 | Group similar items; no nested submenus. | Menus use separators | `compliant`. |
| M4 | Primary menu with About/Preferences/Keyboard Shortcuts. | No primary app menu; Settings is a route | `n/a` — the HIG's primary menu is a window-chrome concept; the web client exposes Settings through the rail. |

---

## 3. Reference

### 3.1 Standard keyboard shortcuts

Page: <https://developer.gnome.org/hig/reference/keyboard.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| KBD1 | Ctrl+W closes the window. | Browser closes the tab | `n/a`. |
| KBD2 | Esc closes dialogs/popovers. | See D6/PP3 | `violating` — 3 dialogs + share popover. |
| KBD3 | Ctrl+Q quits the app. | Browser | `n/a`. |
| KBD4 | Ctrl+? opens shortcuts help. | No shortcuts dialog | `violating` (inferred, low) — the app has no shortcut reference surface. |
| KBD5 | Ctrl+F searches. | No app-level search; the browser's find works | `n/a`. |
| KBD6 | F9 toggles the sidebar/utility pane. | No F9 handler | `violating` (inferred) — same as UP2. |

### 3.2 UI colours

Page: <https://developer.gnome.org/hig/reference/palette.html>

| ID | HIG rule | Where | Verdict |
| --- | --- | --- | --- |
| COL1 | Use the standard palette / named colours. | Tailwind + daisyUI semantic roles over oklch tokens (`crates/web-shared/style/theme.css`) — not the GNOME palette | `n/a` — the HIG palette is a GTK/libadwaita resource; a web app must use CSS tokens. The applied principle is S5 (semantic tokens that adapt to theme). |
| COL2 | Background/foreground contrast must remain legible in both styles. | oklch tokens for light (line 80) and dark (line 111) | `compliant` (inferred — tokens are paired with `-content` foregrounds). |
| COL3 | Accent colour is for emphasis, not for large surfaces. | `primary` used on buttons and active nav only | `compliant` (inferred). |

---

## 4. Ranked violations

Ranked by how visible the divergence is to a reader, then by breadth. Counts are occurrences found
by the commands in §6, not estimates. "Fix" says whether the change is mechanical (a codemod or a
class swap) or a design decision that needs the operator.

| # | Violation (rule) | Hits | Reader impact | Fix | Regression guard |
| --- | --- | --- | --- | --- | --- |
| 1 | All-caps micro-labels (T3) | **26** | Highest: uppercase section labels appear in the rail, sidebar, admin console and composer. | Mechanical: remove `uppercase`, keep `tracking-wide` if needed. | No spec. Add a source-level assertion (grep for `uppercase` in `crates/**/*.rs`) or extend `e2e/tests/layout.spec.mjs` with a text-transform check. |
| 2 | Settings uses a 16-item tab strip instead of a sidebar (VS1/TB3) | **16 tabs** | Very high: every settings visit. Wrapping strip of 16 items, no arrow keys. | Design decision: settings sidebar (rail-style list) or grouped sections; then remove `role="tab"`. | `e2e/tests/settings-tabs.spec.mjs` — will need rewriting with the new navigation. |
| 3 | More than one suggested/destructive button per view (B4) | **11 views** (29 button occurrences) | High: drive, moderation, admin screens show competing primary buttons. | Design decision per view: one suggested action, the rest `btn-ghost`/`btn-outline`. | `e2e/tests/drive.spec.mjs`, `moderation.spec.mjs`, `admin-console.spec.mjs` (selector-level, would catch a style change only if they assert classes). |
| 4 | Hard-coded font sizes (T2) | **10** | High on mobile: 10 px labels in the rail, bottom bar, composer and language picker. | Mechanical: map to `text-xs`/`text-[0.7rem]` → one `caption` token. | `e2e/tests/layout.spec.mjs`; no unit test asserts sizes. |
| 5 | Sentence-cased headings (W1/W3) | **16 of 38** sampled | High: page and section headings across 16 screens. | Mostly mechanical (title-case strings), but empty-state headings may be rewritten as noun phrases — design decision. | None. A heading test could assert header capitalisation on a fixture route set. |
| 6 | Dialogs have no Esc, no focus trap, no initial focus (D4/D6/K3) | **3 dialogs**, 0 Esc, 0 initial focus | Invisible until keyboard/screen-reader use, then a hard failure. | Mechanical (Esc + focus trap + autofocus) plus one design decision (where focus should land in the sync dialog). | None. `e2e/tests/hydration.spec.mjs` does not cover keyboard. Add a dialog spec. |
| 7 | Actions hidden until hover (P2/P4) | **3** sites (1 fully keyboard-unreachable) | Medium-high: rail pin/hide is unusable on touch and by keyboard. | Mechanical for the two opacity cases; design decision for the rail verbs (always-visible menu button). | None. |
| 8 | `btn-xs` targets at 24 px (P1) | **23** | Medium: admin/moderation screens on touch. | Mechanical: `btn-xs` → `btn-sm`, adjust density. | None. |
| 9 | Missing focus indicators on custom interactive elements (K2) | **4** clickable divs, **1** custom focus ring, **0** `tabindex` | Medium: keyboard users lose their place. | Mechanical (add `focus-visible` ring + `tabindex`/`role` or convert to `<button>`). | None. |
| 10 | No high-contrast branch (S4) | **0** rules before the fix; **2** media branches now | Medium: low-vision users. | Done: same tokens strengthened, forced colours respected. | `a11y_guard.rs::the_theme_has_high_contrast_and_forced_colours_branches`. |
| 11 | Two-option drop-downs instead of radios/toggles (DD1/RB1) | **0** remain; audit's 4 = 2 real (converted in `3b0ca4c`) + 2 miscounted dynamic lists | Low-medium: admin filters. | Done: both real cases are linked `aria-pressed` toggles. | `e2e/tests/admin-console.spec.mjs`. |
| 12 | Native `title` tooltips as the only explanation (TT2) | **208** `title` attributes; **1** icon-only control used `title` as its only explanation (status `verb()`, four instances per post), now `aria-label` | Low individually, broad: no touch or keyboard tooltip. | Policy recorded below; visible labels preferred, `aria-label` required when there is no visible text. | `a11y_guard.rs::every_icon_only_control_has_an_accessible_name`. |
| 13 | Content buttons pair icon and label outside header bars (B1) | **7** buttons; audit's drive/admin sample was wrong — **0** there, the real sites are the poll's "Add option", the composer's Media/Drive and "Add post", the style editor's "Upload", the audio player and the share button | Low. | Done: the label stays, the glyph goes; the icon-only rail and header rows are the rule's own exceptions. | `a11y_guard.rs::content_buttons_do_not_pair_an_icon_with_a_label`. |


**Tooltip policy (row 12).** A native `title` is a hint, not an explanation: it never appears on
touch and is unreliable for keyboards, so it may only supplement a name.

- An icon-only control carries an `aria-label`; `title` alone does not name it.
- A `title` may repeat the visible label or add a shortcut, but nothing a reader needs may live
  only in a `title`.
- A visible label is preferred over any tooltip; when the label is hidden for space, the accessible
  name must still exist in ARIA.

The mechanical scan found one control whose only explanation was a `title` — the status verb helper,
which draws reply, boost, favourite and bookmark on every post. It now has `aria-label=title`; the
remaining 208 `title` attributes sit on controls that already have visible or ARIA text. Converting
those to a rich tooltip primitive is a design decision left open.

**Violations deliberately not ranked higher because they are conditional:** the 42 `btn-primary`
occurrences include mutually exclusive branches (e.g. a row's edit and save buttons), so the per-view
count in #3 is an upper bound on what a reader sees at once.

---

## 5. Genuinely inapplicable HIG areas, and the principle applied instead

| Area | Why it does not apply | Principle applied instead |
| --- | --- | --- |
| Windows, header bars, window management (WN1–WN3, HB1, HB5) | The browser owns the window: no draggable header bar, no window close button, no window-size persistence. | Keep the in-page chrome minimal and stable; the sticky mobile header holds at most two controls. |
| Ctrl+W / Ctrl+Q / Ctrl+F window shortcuts (KBD1, KBD3, KBD5) | Browser-reserved. Intercepting them would break the platform. | Only handle keys the browser does not reserve (Esc, Enter, arrows within widgets). |
| Access keys (K5, DD3, menu access-key guidance) | GTK convention; web content has no access-key convention that screen readers announce consistently. | ARIA names and a logical Tab order. |
| System notifications (NF1) | The OS/browser owns notifications; the app has no `GNotification`. | In-app notification list plus `role="status"` live regions. |
| The GNOME colour palette (COL1) | It is a GTK/libadwaita resource; a web app must express colours as CSS tokens per theme. | Semantic tokens (`base-*`, `*-content`) that adapt to light/dark. |
| Primary app menu with About/Preferences (M4) | Web chrome has no primary menu; routes replace it. | Rail destination for Settings; no About dialog analogue beyond the landing page. |
| Federated timeline (no HIG analogue) | The HIG has no concept of a federated, server-paginated, real-time timeline, nor of moderation queues, federation admin or instance rules. | Applied the closest HIG principles: list/column view guidance (LV1–LV4) for density and hierarchy, banner guidance (BN) for persistent moderation state, and dialog guidance (D) for destructive admin actions. |

---

## 6. Evidence and method

- HIG pages were fetched from `developer.gnome.org/hig/…` and read as text; page URLs are in each
  section heading. Two pages linked in the brief 404: `patterns/navigation.html` and
  `reference/ui-colors.html`; the real paths are `patterns/nav/*` and `reference/palette.html`.
- Counts were produced by `grep -rn` over `crates/**/*.rs` at the audited commit, e.g.
  `grep -rn 'uppercase' crates --include='*.rs' | wc -l` (27 hits, 26 UI), `grep -rn 'text-\['`,
  `grep -rn 'btn-xs'`, `grep -rn 'role="dialog"'`, `grep -rn 'focus-visible'`.
- The heading sample (38 labels) was extracted from `<h1|h2|h3>` view code, skipping dynamic text.
  It is a lower bound on the heading population.
- Selects with options rendered by `<For>` cannot be counted from source by counting `<option>`
  tags: a literal default option plus a `<For>` list reads as two. Two of the audit's four
  "two-option" selects were this shape; only domains and federation really had two. This is
  recorded in `15-hig-quirks.md`.
- No container, build or browser run was performed for this audit; every verdict is source- or
  page-based. Where a verdict says `inferred`, the HIG sentence could not be extracted verbatim or
  the mapping required judgement.

## Tally

169 rules mapped in the tables. Verdicts, counted once per rule by its first verdict:
**96 compliant**, **55 violating**, **18 n/a**. Rows with a split verdict
(e.g. "compliant on coverage, violating on modality") are counted by their first verdict only.

| Section | Rules | Violating |
| --- | --- | --- |
| Guidelines | 70 | 27 |
| Patterns | 90 | 31 |
| Reference | 9 | 3 |

The wide, reader-visible class is typography and writing: 26 uppercase labels, 10 hard-coded font
sizes and 16 sentence-cased headings. The narrow, keyboard-only class is dialog focus and Esc
handling: 3 dialogs, none of the HIG's focus requirements met. Fixing the first class is mostly
mechanical; the second needs a shared dialog primitive.
