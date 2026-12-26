# Nodus Web UX & Accessibility Redesign Plan

**Standards:** GNOME HIG UX & Interaction Principles (preserving Nodus's existing daisyUI visual theme) + WCAG 2.1 AA  
**Scope:** `web/crates/web-shared/style/`, `web/crates/ui/`, `web/crates/pages/`, `web/crates/shell/`, `web/crates/web-client/`

---

## 1. Baseline Audit Summary

Audited 15 routes across Desktop (`1440×900`) and Mobile (`390×844`) using Playwright against `web/dist` with full API fixtures (`stubApi` + `adminApi`).

| Category | Key Findings |
| :--- | :--- |
| **Focus Visibility (WCAG 2.4.7)** | Desktop navigation rail links (`Notifications`, `Messages`, `Search`, `People`, `Saved`, `Scheduled`, `Lists`, `Libraries`, `Settings`, `Moderation`, `Administration`) render with `outline: none` and `box-shadow: none` on keyboard `Tab`. |
| **Touch Targets (Mobile)** | Sub-44×44px interactive targets across all views: `/home` (24), `/settings` (26), `/admin` (20), `/moderation` (15), `/more` (8). `MobileTop` wordmark is `49×24px`. |
| **Accessible Names (WCAG 4.1.2)** | 3 unlabeled controls on `/home` (avatar link, secondary link, `text-error` button) and 1 unlabeled `btn btn-outline btn-sm` button on `/settings`. |
| **Heading Hierarchy (WCAG 1.3.1)** | On `/home`, `<h2>New post</h2>` precedes `<h1>Home</h1>`. Loading/error states on `/@ada` and `/@ada/100` render without a visible `<h1>`. |
| **UX & Interaction Friction** | Settings and Admin render a **double sidebar** (rail + plain text sub-nav). `MobileTop` has only a small wordmark with no view title or back button on subviews. Composer uses dashed-border buttons and unclear primary CTA hierarchy. Blocking/overflowing error banners on mobile instead of non-blocking toasts. |

---

## 2. GNOME HIG UX & Interaction Principles (Existing Theme Preserved)

> **Visual Theme:** Keep Nodus's existing daisyUI light/dark palette, surface tokens, and card styling intact. Do **not** reskin to Libadwaita/GTK.

### 2.1 Adaptive Navigation & Minimal Top Chrome
- **Desktop (≥ `60rem` / `960px`):** Keep the existing `60rem` breakpoint and left rail structure (so `layout.spec.mjs` stays green), while refining spacing, keyboard focus rings, and reducing redundant chrome.
- **Mobile (< `60rem`):** Keep the 5-item bottom bar (`Home`, `Messages`, `Notifications`, `Search`, `More`) with `48px` hit targets. Upgrade `MobileTop` into a minimal top bar (`min-h-12`) showing a back button on subviews (`/settings/*`, `/status/*`, `/@*`, `/lists/*`), the current view title, and a primary/overflow menu action when needed.

### 2.2 Flattened Submenus & Overflow Menus (Before → After Mapping)

| Area                          | Before                                                           | After                                                                                                                                                                              |
| :---------------------------- | :--------------------------------------------------------------- | :--------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Account / Session Actions** | Split between rail profile card and `/settings` Account page     | Consolidated account popover menu (Profile, Switch Account, Sign Out) with keyboard shortcut hints                                                                                 |
| **Settings & Admin Sub-Nav**  | Plain unstyled text column beside the main rail (double sidebar) | Flattened, clearly styled sub-navigation (responsive horizontal tabs/pills on narrow screens, clean active-state nav on desktop) with a Back button on mobile                      |
| **Post / Status Actions**     | Flat row of mixed icon + text links with small hit areas         | Primary actions (`Reply`, `Boost`, `Favourite`, `Bookmark`) + consolidated `⋯` overflow popover (Copy Link, Mute, Block, Report, Delete) with clear sections and `Escape` to close |
| **Mobile `/more` Page**       | Compact list items below 44px height                             | Spacious `48px` rows with clear section grouping and trailing chevrons                                                                                                             |

### 2.3 Action Hierarchy, Spacing & Non-Blocking Feedback
- **Clear Primary vs. Destructive Hierarchy:** Use existing daisyUI semantics consistently — subtle `btn-ghost` / `btn-soft` for secondary/toolbar actions (replacing dashed borders in the Composer), a single `btn-primary` CTA per view (`Post`, `Save`, `Add Account`), and `btn-error` strictly for irreversible destructive actions (`Sign Out`, `Delete`, `Move Account`, `Suspend`).
- **Comfortable Spacing & Line Lengths:** Enforce readable `60–75ch` (`max-w-[68ch]`) max-widths for posts/threads and `max-w-[720px]` for settings/forms, with consistent spacing rhythm and no horizontal overflow on mobile.
- **Forgiving, Non-Blocking Feedback:** Introduce a non-blocking toast stack (`role="status"` / `aria-live="polite"`) with **Undo** support for reversible actions (e.g., bookmark/mute/delete draft) and transient notices, replacing intrusive solid alert banners where appropriate.

---

## 3. Accessibility Standards (WCAG 2.1 AA)

1. **Color Contrast:** Verify ≥ `4.5:1` for normal text and ≥ `3:1` for large text & UI controls in both light and dark modes (and `prefers-contrast: more`).
2. **Landmarks & Headings:** Maintain one `<main>`, `<header>`, `<nav aria-label="...">`, and a visible-on-focus skip-to-content link. Fix heading order on `/home` (`<h1>` before `<h2>`) and ensure every route (including loading/error states on `/@ada` and `/@ada/100`) renders a visible `<h1>`.
3. **Keyboard & Focus:** Add a clear, high-contrast `:focus-visible` ring globally on all interactive elements (fixing the `outline: none` rail links). Ensure focus trapping in modals/dialogs and `Escape`-to-close with focus restoration on all popovers.
4. **Touch Targets & Motion:** Enforce minimum `44×44px` hit areas on mobile interactive controls and respect `prefers-reduced-motion: reduce`.

---

## 4. Implementation Order (Reviewable Milestones)

1. **Milestone 1 — Accessibility Foundations, Focus Rings & Spacing**
   - Add global `:focus-visible` ring styles, `44×44px` mobile touch target helpers, readable `60–75ch` content width utilities, and `prefers-reduced-motion` coverage in `web/crates/web-shared/style/theme.css` & `app.css` (preserving all existing daisyUI color/surface tokens).
2. **Milestone 2 — Adaptive Navigation & Minimal Top Chrome**
   - Upgrade `MobileTop` & `MobileBar` (`web/crates/ui/src/components/shell/`) with `44px+` touch targets, view title, and back button on subviews; refine desktop rail focus/spacing and mobile `/more` rows.
3. **Milestone 3 — Core Views, Heading Hierarchy & Action Hierarchy**
   - Fix heading hierarchy (`<h1>` before `<h2>` on `/home`; `<h1>` on profile/thread loading states), add missing `aria-label`s on `/home` and `/settings`, clean up Composer button hierarchy (flat secondary + single primary CTA), and flatten Settings/Admin sub-navigation.
4. **Milestone 4 — Overflow Popovers, Dialogs & Undo Toasts**
   - Consolidate secondary/overflow actions into keyboard-accessible popovers (`Escape` to close, focus restoration) and add non-blocking Undo toast notifications.

Each milestone will be followed by a rebuild, desktop + mobile screenshot comparison, keyboard/a11y re-audit, and `web/e2e/` regression verification.
