# HIG audit — quirks and evidence caveats

Companion to `15-hig-conformance.md`. Records how the evidence was gathered and where a count in
that document is a lower bound, so later children do not "fix" a number that is an artefact of the
extraction method.

- **Audited commit:** `9c15317b7c89b67827be80ba18c6233df23511cb`, working tree dirty (concurrent
  edits to `crates/pages/src/pages/settings/form/mod.rs`, `crates/web-client/src/app.rs`,
  `crates/web-client/src/routes/settings/profile/mod.rs`, `e2e/tests/profile-media.spec.mjs`).
  Line numbers in those files are from the working tree, not the commit.
- **Two HIG paths in the brief 404.** `patterns/navigation.html` and `reference/ui-colors.html` do
  not exist; the live pages are `patterns/nav/*` (browsing, sidebars, tabs, view-switchers) and
  `reference/palette.html`. All URLs in the conformance doc are the live ones.
- **Selects with dynamic options are invisible to source counting.** A `<select>` whose options are
  rendered by `<For>` has one literal `<option>` in source. The `<select>` count (28) is exact; the
  "fewer than three options" count (4) was inflated by two selects whose literal default option sits
  beside a `<For>` list (scanners, accounts); only domains and federation really had two.
- **Heading sample is a lower bound.** The 38 heading labels were extracted from view code that
  renders `<h1>/<h2>/<h3>`; headings built from a dynamic expression were skipped. "16 of 38" is
  therefore "16 of the sample", not "16 of all headings".
- **Only one shell threshold was ever live.** The compiled stylesheet carried a `.nodus-shell` grid
  with a `68rem` breakpoint, but no element applied the class; `frame/mod.rs:84` expresses the shell
  with Tailwind `xl`. At the audit that was Tailwind's default `80rem`, and it is now `60rem`,
  pinned by `--breakpoint-xl` in `crates/web-shared/style/app.css` so a phone browser's desktop
  mode (about 980 CSS px, 61.25rem) gets the desktop shell while real phone widths keep the phone
  one. The dead grid was removed and the live gutters now animate in at `60rem`.
- **`btn-xs` is 24 px, not "small by accident".** daisyUI computes it as `--size-field * 6` with
  `--size-field: .25rem` in `crates/web-shared/style/theme.css`; the 44 px floor used in the
  conformance doc is an inferred WCAG 2.5.5 threshold, stated as such because the HIG gives no px
  value.
- **Verdicts marked `inferred` are exactly that.** They are rules where the page's sentence could not
  be extracted verbatim (prose pages such as app naming) or where the mapping required judgement.
  They are not guesses about what the HIG says, but they should be re-read against the page before a
  child acts on them.
- **No browser, container or build was run.** Every count comes from `grep -rn` over
  `web/crates/**/*.rs` at the audited commit; no visual check was performed, so contrast and motion
  verdicts are source-level (tokens and media queries), not measured.
- **No a11y or style regression test exists.** The e2e suite (`web/e2e/tests/`, 32 specs) has no
  accessible-name, focus-order or text-transform assertion. The only layout guarantee in Rust is the
  class-string assertion in `crates/ui/src/components/frame/mod.rs:362-364`.
