//! A read that finishes after the screen that asked for it is gone.
//!
//! The browser runtime hands every screen a completion callback owned by that screen, and a
//! callback is disposed with the component. Calling it after navigation (or after the shell's
//! hydration hand-over replaces the first screen) is what raised
//! "Tried to access a reactive value that has already been disposed" and left the page
//! unreachable, so this holds a response open until the reader has left the screen and then
//! lets the callback answer.

import { expect, test } from '@playwright/test'

import { CORS, hydrated, signedIn, status, stubApi } from '../fixtures.mjs'

async function openThenLeave(page, { url, pattern, json, leave }) {
  const errors = []
  page.on('pageerror', (error) => errors.push(error.message))

  let release
  const gate = new Promise((resolve) => {
    release = resolve
  })
  let held = 0

  await stubApi(page)
  // Registered after `stubApi` so this handler is the newest one for the endpoint.
  await page.route(pattern, async (route) => {
    held += 1
    await gate
    await route.fulfill({ headers: CORS, json })
  })
  await signedIn(page)
  await page.goto(url)
  await hydrated(page)

  await leave(page)
  // The request is the one under test: if the screen never asked, nothing was disposed.
  await expect.poll(() => held).toBeGreaterThan(0)
  release()
  await page.waitForTimeout(500)
  expect(errors).toEqual([])
}

test('leaving the home timeline while it loads does not dispose its answer', async ({ page }) => {
  test.skip(test.info().project.name !== 'desktop', 'the tab strip is the desktop home header')
  await openThenLeave(page, {
    url: '/home',
    pattern: '**/api/v1/timelines/home**',
    json: [status()],
    leave: async () => {
      await page.getByRole('tab', { name: 'Local' }).click()
      await expect(page).toHaveURL(/\/home\/local$/)
    },
  })
})

test('leaving the directory while it loads does not dispose its answer', async ({ page }) => {
  test.skip(test.info().project.name !== 'desktop', 'the rail is the desktop navigation')
  await openThenLeave(page, {
    url: '/directory',
    pattern: '**/api/v1/directory**',
    json: [],
    leave: async () => {
      await page.locator('nav a').filter({ hasText: 'Home' }).first().click()
      await expect(page).toHaveURL(/\/home$/)
    },
  })
})

test('leaving lists while they load does not dispose their answer', async ({ page }) => {
  test.skip(test.info().project.name !== 'desktop', 'the rail is the desktop navigation')
  await openThenLeave(page, {
    url: '/lists',
    pattern: '**/api/v1/lists**',
    json: [],
    leave: async () => {
      await page.locator('nav a').filter({ hasText: 'Home' }).first().click()
      await expect(page).toHaveURL(/\/home$/)
    },
  })
})
