//! The settings sidebar: a link is drawn only when its capability is published.
//!
//! Sixteen sections is past the five a view switcher can carry, so this surface is a
//! grouped list of links, not a tab strip (HIG `patterns/nav/view-switchers.html`). The
//! list is not a composite widget: Tab and the browser's link order move through it, and
//! `aria-current="page"` marks where the reader is. Wide screens paint it as a column
//! beside the cards; below the `xl` breakpoint it collapses into a `<details>` disclosure.
//!
//! A link is the one place where a wrong guess is visible before a request: a section
//! drawn for a name the server does not publish leads to a page whose every read 404s.
//! These tests make the instance answer narrowly and assert the sidebar, plus the
//! sentence a direct visit gets instead of a blank panel.

import { readFileSync } from 'node:fs'

import { expect, test } from '@playwright/test'

import { CORS, FEATURES, TOKEN, hydrated, signedIn, stubApi } from '../fixtures.mjs'

// The wide paint is the sidebar; the collapsed paint has its own test below.
test.use({ viewport: { width: 1400, height: 900 } })

/** The eleven sections this app gates on a published name. */
const GATED = [
  'notifications',
  'preferences',
  'filters',
  'muted',
  'blocked',
  'domain-blocks',
  'lists',
  'sessions',
  'two-factor',
  'export',
  'media',
]

/** Every name this app's settings sidebar knows how to read. */
const SERVED = FEATURES

/** Sections whose gate is `None`: the shell's own forms, drawn on any server. */
const UNGATED = ['account', 'profile', 'appearance', 'featured-tags', 'instance']

function sidebar(page) {
  return page.locator('nav[aria-label="Settings"]')
}

function sectionLink(page, slug) {
  return sidebar(page).locator(`a[href="/settings/${slug}"]`)
}

test('a server that publishes every name draws every gated and ungated link', async ({ page }) => {
  await stubApi(page, { features: SERVED })
  await signedIn(page)
  await page.goto('/settings/account')
  await hydrated(page)

  for (const slug of [...UNGATED, ...GATED]) {
    await expect(sectionLink(page, slug)).toBeVisible()
  }
  await expect(sidebar(page).locator('a[href^="/settings/"]')).toHaveCount(
    UNGATED.length + GATED.length,
  )
  // The old shape is gone: no tab list and no tab roles survive on this surface.
  await expect(page.getByRole('tablist')).toHaveCount(0)
  await expect(page.getByRole('tab')).toHaveCount(0)
})

test('the current section is marked with aria-current, and only that one', async ({ page }) => {
  await stubApi(page, { features: SERVED })
  await signedIn(page)
  await page.goto('/settings/account')
  await hydrated(page)

  await expect(sectionLink(page, 'account')).toHaveAttribute('aria-current', 'page')
  await expect(sidebar(page).locator('a[aria-current="page"]')).toHaveCount(1)
})

test('the sidebar groups its links under named headings', async ({ page }) => {
  await stubApi(page, { features: SERVED })
  await signedIn(page)
  await page.goto('/settings/account')
  await hydrated(page)

  await expect(sidebar(page).locator('h2')).toHaveText([
    'Account',
    'Content',
    'Security',
    'Your data',
    'This server',
  ])
  await expect(sidebar(page).locator('ul[role="list"]')).toHaveCount(5)
})

test('the instance page heads itself with its own name, not the generic title', async ({
  page,
}) => {
  await stubApi(page, { features: SERVED })
  await signedIn(page)
  await page.goto('/settings/instance')
  await hydrated(page)

  const banner = page
    .locator('main header')
    .filter({ has: page.getByRole('heading', { level: 1, name: 'Instance', exact: true }) })
  await expect(banner).toBeVisible()
  await expect(banner).toContainText(
    "What this server says about itself, and this app's sync and feeds.",
  )
  // The word still names the area for assistive tech, through the sidebar's label.
  await expect(page.getByRole('heading', { level: 1, name: 'Settings', exact: true })).toHaveCount(
    0,
  )
  await expect(sidebar(page)).toBeVisible()
})

test('a server without mutes and blocks drops only those two links', async ({ page }) => {
  const narrower = SERVED.filter((name) => name !== 'mutes' && name !== 'blocks')
  await stubApi(page, { features: narrower })
  await signedIn(page)
  await page.goto('/settings/account')
  await hydrated(page)

  await expect(sectionLink(page, 'muted')).toHaveCount(0)
  await expect(sectionLink(page, 'blocked')).toHaveCount(0)
  for (const slug of ['domain-blocks', 'sessions', 'two-factor', 'export', ...UNGATED]) {
    await expect(sectionLink(page, slug)).toBeVisible()
  }
})

test('a seeded answer paints before the probe, so no link is drawn and then removed', async ({
  page,
}) => {
  // A static deploy has no server island. A `trunk build` is served with one injected here,
  // the way the server paints it, and `/api/v1/meta` answers every name late: a sidebar that
  // waited for the probe would draw Muted first and the test would record it.
  const features = SERVED.filter((name) => name !== 'mutes' && name !== 'blocks')
  const island = JSON.stringify({
    capabilities: { contract: '0.1.0', provider: 'nodus', features, unknown: [] },
  })
  const html = readFileSync(new URL('../../dist/index.html', import.meta.url), 'utf8').replace(
    '<body>',
    `<body><script id="nodus-page" type="application/json">${island}</script>`,
  )
  await page.route('**/settings/account', (route) =>
    route.fulfill({ body: html, contentType: 'text/html' }),
  )
  await page.addInitScript(() => {
    window.__drewMuted = false
    new MutationObserver(() => {
      if (document.querySelector('a[href="/settings/muted"]')) {
        window.__drewMuted = true
      }
    }).observe(document, { childList: true, subtree: true })
  })
  await stubApi(page, { features: SERVED })
  await page.route('**/api/v1/meta', async (route) => {
    await new Promise((resolve) => setTimeout(resolve, 500))
    await route.fallback()
  })
  await signedIn(page)
  await page.goto('/settings/account')
  await hydrated(page)

  await expect(sectionLink(page, 'muted')).toHaveCount(0)
  await expect(sectionLink(page, 'blocked')).toHaveCount(0)
  await expect(sectionLink(page, 'domain-blocks')).toBeVisible()
  expect(await page.evaluate(() => window.__drewMuted)).toBe(false)
})

test('a late answer without media or mutes removes them from their still-filled groups', async ({
  page,
}) => {
  // No seeded island: the first client paint has no answer, so both links are drawn.
  // `/api/v1/meta` waits until that paint is live, then answers without `media_library` or
  // `mutes`. Export keeps `Your data` open and Filters keeps `Content` open, so the groups
  // stay and only their inner lists change.
  const features = SERVED.filter((name) => name !== 'media_library' && name !== 'mutes')
  await stubApi(page, { features })
  let release
  const held = new Promise((resolve) => {
    release = resolve
  })
  await page.route('**/api/v1/meta', async (route) => {
    await held
    await route.fallback()
  })
  await signedIn(page)
  await page.goto('/settings/account')
  await hydrated(page)

  await expect(sectionLink(page, 'media')).toBeVisible()
  await expect(sectionLink(page, 'muted')).toBeVisible()
  release()

  await expect(sectionLink(page, 'media')).toHaveCount(0)
  await expect(sectionLink(page, 'muted')).toHaveCount(0)
  await expect(sectionLink(page, 'export')).toBeVisible()
  await expect(sectionLink(page, 'filters')).toBeVisible()
})

test('a direct visit to a hidden section names the server, not a blank panel', async ({
  page,
}) => {
  const narrower = SERVED.filter((name) => name !== 'mutes')
  await stubApi(page, { features: narrower })
  await signedIn(page)
  await page.goto('/settings/muted')
  await hydrated(page)

  await expect(page.getByText('This instance does not serve the mute list.')).toBeVisible()
  await expect(sectionLink(page, 'muted')).toHaveCount(0)
  // The explanation is not an error page: the rest of settings still works.
  await expect(sectionLink(page, 'account')).toBeVisible()
})

test('two-factor is absent when the instance does not publish the name', async ({ page }) => {
  const without = SERVED.filter((name) => name !== 'two_factor')
  await stubApi(page, { features: without })
  await signedIn(page)
  await page.goto('/settings/account')
  await hydrated(page)

  await expect(sectionLink(page, 'two-factor')).toHaveCount(0)
  // The section's absence is stated where a reader lands, not left as a blank panel.
  await page.goto('/settings/two-factor')
  await hydrated(page)
  await expect(
    page.getByText('This instance does not serve two-factor authentication.'),
  ).toBeVisible()
})

test('two-factor opens the page that the instance itself serves', async ({ page }) => {
  await stubApi(page, { features: SERVED })
  await signedIn(page)
  await page.goto('/settings/account')
  await hydrated(page)

  await expect(sectionLink(page, 'two-factor')).toBeVisible()
  await sectionLink(page, 'two-factor').click()
  await hydrated(page)

  // The section is a door to the instance's own HTML settings, which is where the
  // password login proves the second factor; this app draws no state of its own.
  const open = page.getByRole('link', { name: "Open this instance’s two-factor settings" })
  await expect(open).toBeVisible()
  await expect(open).toHaveAttribute('href', '/auth/2fa')
  await expect(page.getByText("asked for by the instance’s login")).toBeVisible()

  // The door is the instance's server-rendered page, so the click must be a full document
  // navigation. The SPA router intercepting it would push `/home` and lose the page.
  await page.route('**/auth/2fa', (route) =>
    route.fulfill({
      body: '<!doctype html><title>Two-factor settings</title><h1>Two-factor settings</h1>',
      contentType: 'text/html',
    }),
  )
  const document = page.waitForRequest(
    (request) => request.isNavigationRequest() && request.url().endsWith('/auth/2fa'),
  )
  await open.click()
  await document
  await expect(page).toHaveURL(/\/auth\/2fa$/)
  await expect(page.getByRole('heading', { name: 'Two-factor settings' })).toBeVisible()
})

test('the export download asks the instance with the bearer token', async ({ page }) => {
  await stubApi(page, { features: SERVED })
  const calls = []
  await page.route('**/api/v1/accounts/*/export', (route) => {
    const request = route.request()
    if (request.method() === 'OPTIONS') {
      return route.fulfill({ status: 204, headers: CORS })
    }
    calls.push({
      method: request.method(),
      url: request.url(),
      authorization: request.headers().authorization,
    })
    return route.fulfill({ headers: CORS, json: { account: { id: '1' } } })
  })
  await signedIn(page)
  await page.goto('/settings/export')
  await hydrated(page)

  const arrived = page.waitForEvent('download')
  await page.getByRole('button', { name: 'Download your data' }).click()
  const file = await arrived

  expect(file.suggestedFilename()).toBe('nodus-export.json')
  expect(calls).toEqual([
    {
      method: 'GET',
      url: 'https://stub.instance/api/v1/accounts/1/export',
      authorization: `Bearer ${TOKEN}`,
    },
  ])
  const stream = await file.createReadStream()
  const chunks = []
  for await (const chunk of stream) chunks.push(chunk)
  expect(JSON.parse(Buffer.concat(chunks).toString())).toEqual({ account: { id: '1' } })
})

test.describe('below the wide breakpoint', () => {
  test.use({ viewport: { width: 390, height: 844 } })

  test('the sidebar collapses into a disclosure naming the current section', async ({ page }) => {
    await stubApi(page, { features: SERVED })
    await signedIn(page)
    await page.goto('/settings/profile')
    await hydrated(page)

    await expect(sidebar(page)).toBeHidden()
    const disclosure = page.locator('details').filter({ hasText: 'Settings sections' })
    await expect(disclosure).toBeVisible()
    await expect(disclosure.locator('summary')).toContainText('Profile')
    // Collapsed until the reader opens it: the list does not push the cards down.
    await expect(disclosure.locator('a[href="/settings/account"]')).toBeHidden()

    await disclosure.locator('summary').click()
    await expect(disclosure.locator('a[href="/settings/account"]')).toBeVisible()
    await expect(disclosure.locator('a[href="/settings/profile"]')).toHaveAttribute(
      'aria-current',
      'page',
    )
  })
})
