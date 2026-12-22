//! The administration sidebar: grouped links on wide screens, a disclosure below them.
//!
//! Fourteen sections are past the five a view switcher can carry, so the area uses the same
//! grouped link list as Settings (HIG `patterns/nav/view-switchers.html`) rather than a
//! wrapping tab strip. The current page is claimed once with `aria-current="page"`; below
//! `xl` the list collapses into a one-line disclosure that names the current section.

import { expect, test } from '@playwright/test'

import { FEATURES, HOST, adminApi, granted, hydrated, signedIn, stubApi } from '../fixtures.mjs'

test.use({ viewport: { width: 1400, height: 900 } })

const GROUPS = ['Operations', 'Federation', 'Content and conduct', 'Instance configuration']

/** The sections in the order the grouped sidebar draws them. */
const ADMINISTRATION = [
  'Overview',
  'Audit log',
  'System',
  'Protocol',
  'Allowed domains',
  'Relays',
  'Deliveries',
  'Scanners',
  'Canned replies',
  'Escalation',
  'Announcements',
  'Instance rules',
  'Mail domains',
  'Settings transfer',
]

/** Every section's address, in the same order. */
const SLUGS = [
  'overview',
  'audit',
  'system',
  'protocol',
  'domains',
  'relays',
  'federation',
  'scanners',
  'replies',
  'escalation',
  'announcements',
  'rules',
  'email',
  'settings-transfer',
]

function sidebar(page) {
  return page.locator('nav[aria-label="Administration"]')
}

function current(page) {
  return page.locator('nav[aria-label="Administration"] a[aria-current="page"]')
}

function sectionLink(page, slug) {
  return sidebar(page).locator(`a[href="/admin/${slug}"]`)
}

async function consoleOpen(page) {
  await stubApi(page)
  await adminApi(page)
  await signedIn(page)
  await granted(page)
}

test('the console is a grouped link list, not a tab strip', async ({ page }) => {
  await consoleOpen(page)
  await page.goto('/admin/overview')
  await hydrated(page)

  const links = sidebar(page).locator('a')
  await expect(links).toHaveCount(ADMINISTRATION.length)
  expect(await links.allInnerTexts()).toEqual(ADMINISTRATION)
  await expect(sidebar(page).locator('h2')).toHaveText(GROUPS)
  await expect(sidebar(page).locator('ul[role="list"]')).toHaveCount(GROUPS.length)
  await expect(sidebar(page).getByRole('tab')).toHaveCount(0)
  await expect(page.getByRole('tablist')).toHaveCount(0)

  // One claim, in the wide list; the collapsed copy names the section in its summary.
  await expect(current(page)).toHaveCount(1)
  await expect(current(page)).toHaveAttribute('href', '/admin/overview')
})

test('every administration page marks exactly one current link', async ({ page }) => {
  await consoleOpen(page)
  await page.goto('/admin/overview')
  await hydrated(page)

  for (const [index, slug] of SLUGS.entries()) {
    if (index > 0) {
      await sidebar(page).locator(`a[href="/admin/${slug}"]`).click()
      await expect(page).toHaveURL(new RegExp(`/admin/${slug}$`))
    }
    await expect(current(page)).toHaveCount(1)
    await expect(current(page)).toHaveAttribute('href', `/admin/${slug}`)
    await expect(page.locator('[aria-current="page"]')).toHaveCount(1)
  }
})

test('a late answer drops omitted sections from a group that keeps its other links', async ({
  page,
}) => {
  // Two reads of `/api/v1/meta` decide this screen: the instance's own answer on `HOST`
  // opens the console, and the capabilities the screens gate on come from this app's
  // origin. Holding only the latter leaves the first client paint with no answer, so the
  // sidebar lists every section. Releasing it narrows the answer without `admin_topology`
  // or `admin_protocol`; Overview and Audit keep Operations non-empty, so the group stays
  // and only its inner list changes.
  const features = FEATURES.filter(
    (name) => name !== 'admin_topology' && name !== 'admin_protocol',
  )
  await stubApi(page, { features })
  await adminApi(page)
  let release
  const held = new Promise((resolve) => {
    release = resolve
  })
  await page.route(
    (url) => url.pathname === '/api/v1/meta' && url.host !== HOST,
    async (route) => {
      await held
      await route.fallback()
    },
  )
  await signedIn(page)
  await granted(page)
  await page.goto('/admin/overview')
  await hydrated(page)

  await expect(sectionLink(page, 'system')).toBeVisible()
  await expect(sectionLink(page, 'protocol')).toBeVisible()
  release()

  await expect(sectionLink(page, 'system')).toHaveCount(0)
  await expect(sectionLink(page, 'protocol')).toHaveCount(0)
  await expect(sectionLink(page, 'overview')).toBeVisible()
  await expect(sectionLink(page, 'audit')).toBeVisible()
})

test('below xl the sidebar becomes a one-line disclosure naming the section', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await consoleOpen(page)
  await page.goto('/admin/overview')
  await hydrated(page)

  const details = page.locator('details').filter({ hasText: 'Administration sections' })
  const summary = details.locator('summary')
  await expect(sidebar(page)).toBeHidden()
  await expect(summary).toBeVisible()
  await expect(summary).toContainText('Administration sections')
  await expect(summary).toContainText('Overview')
  await expect(details).toHaveJSProperty('open', false)

  // A disclosure is one row, so the first section still has the screen below the heading.
  const box = await summary.boundingBox()
  expect(box.height).toBeLessThan(80)
  await expect(
    page.getByRole('heading', { level: 1, name: 'Administration', exact: true }),
  ).toBeVisible()

  await page.goto('/admin/scanners')
  await hydrated(page)
  await expect(summary).toContainText('Scanners')
})
