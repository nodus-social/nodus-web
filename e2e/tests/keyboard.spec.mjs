//! The keyboard contract HIG asks for, and only the keyboard can prove.
//!
//! Three dialogs — sync consent, the drive picker and a share link — must move focus to
//! their default action, keep Tab inside themselves, close on Escape, and give focus back
//! to the control that opened them. The actions the pointer used to reveal on hover must be
//! reachable without a pointer at all: this spec tabs to each one and reads the reveal it
//! got, so "hover only" cannot quietly come back.

import { expect, test } from '@playwright/test'

import { CORS, hydrated, signedIn, status, stubApi } from '../fixtures.mjs'

// The editor's rail carries the nav verbs; it is drawn at the wide layouts only.
test.use({ viewport: { width: 1400, height: 900 } })

/** One file, in the shape `GET /api/v1/drive/files` answers. */
function file({
  id = 'f1',
  filename = 'notes.txt',
  folder_id = null,
  visibility = 'unlisted_link',
  state = 'ready',
  size = 12,
} = {}) {
  return {
    id,
    folder_id,
    filename,
    mime_type: 'text/plain',
    byte_size: size,
    sha256: '0'.repeat(64),
    visibility,
    processing_state: state,
    created_at: '2026-11-07T12:00:00.000Z',
  }
}

/** The drive reads the picker and the drive screen make, and the share it asks for. */
async function stubDrive(page, { files = [] } = {}) {
  await page.route('**/api/v1/drive**', (route) => {
    const request = route.request()
    const path = new URL(request.url()).pathname.replace(/^\/api\/v1\/drive/, '')
    if (request.method() === 'OPTIONS') {
      return route.fulfill({ status: 204, headers: CORS })
    }
    if (path === '' || path === '/') {
      return route.fulfill({
        headers: CORS,
        json: {
          used_bytes: files.reduce((sum, row) => sum + row.byte_size, 0),
          objects: files.length,
          folders: 0,
        },
      })
    }
    if (path === '/folders') {
      return route.fulfill({ headers: CORS, json: { folders: [] } })
    }
    if (path === '/files') {
      return route.fulfill({ headers: CORS, json: files })
    }
    const share = /^\/files\/([^/]+)\/share$/.exec(path)
    if (share) {
      return route.fulfill({
        headers: CORS,
        json: {
          url: `${new URL(request.url()).origin}/media/share/${'a'.repeat(32)}`,
          expires_at: '2026-11-14T12:00:00.000Z',
        },
      })
    }
    return route.fulfill({ status: 404, headers: CORS, json: { error: 'not stubbed' } })
  })
}

/** Press Tab until `probe` says the active element is the one wanted. */
async function tabUntil(page, probe, what, limit = 240) {
  for (let press = 0; press < limit; press += 1) {
    await page.keyboard.press('Tab')
    if (await page.evaluate(probe)) {
      return
    }
  }
  throw new Error(`Tab never reached ${what}`)
}

/** The reveal a hover-only control owes when focus lands on or inside it. */
async function expectRevealed(container) {
  await expect
    .poll(() =>
      container.evaluate((element) => getComputedStyle(element).opacity),
    )
    .toBe('1')
}

test('the sync dialog focuses its default action, traps Tab, and returns focus', async ({ page }) => {
  await stubApi(page)
  await signedIn(page)
  await page.goto('/settings/instance')
  await hydrated(page)

  const trigger = page.getByRole('button', { name: 'Enable background sync' })
  await expect(trigger).toBeEnabled()
  await trigger.click()

  const dialog = page.getByRole('dialog', { name: 'Start background sync?' })
  const cancel = page.locator('#sync-dialog-cancel')
  const confirm = page.locator('#sync-dialog-confirm')
  await expect(dialog).toBeVisible()
  // Enabling is not destructive, so its own action is the default: Enter confirms.
  await expect(confirm).toBeFocused()

  await page.keyboard.press('Tab')
  await expect(cancel).toBeFocused()
  await page.keyboard.press('Shift+Tab')
  await expect(confirm).toBeFocused()

  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  await expect(trigger).toBeFocused()
})

test('the drive picker focuses its search field, traps Tab, and returns focus', async ({ page }) => {
  await stubApi(page)
  await stubDrive(page, { files: [file()] })
  await signedIn(page)
  await page.goto('/')
  await hydrated(page)

  const trigger = page.getByRole('button', { name: 'Drive', exact: true })
  await trigger.click()

  const dialog = page.getByRole('dialog', { name: 'Choose From Your Drive' })
  const search = page.locator('#drive-picker-search')
  await expect(dialog).toBeVisible()
  // Choosing a file is the one question, so the search field answers it.
  await expect(search).toBeFocused()

  // Search is the first control: Shift+Tab wraps to the last, and Tab wraps back.
  await page.keyboard.press('Shift+Tab')
  await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused()
  await page.keyboard.press('Tab')
  await expect(search).toBeFocused()

  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  await expect(trigger).toBeFocused()
})

test('the share dialog focuses the lifetime it asks about, traps Tab, and returns focus', async ({
  page,
}) => {
  await stubApi(page)
  await stubDrive(page, { files: [file()] })
  await signedIn(page)
  await page.goto('/drive')
  await hydrated(page)

  const trigger = page.getByLabel('Copy a link notes.txt')
  await trigger.click()

  const dialog = page.getByTestId('share-dialog')
  const span = page.locator('#share-dialog-span')
  await expect(dialog).toBeVisible()
  // The span is the dialog's first question and the answer Make link uses.
  await expect(span).toBeFocused()

  await page.keyboard.press('Shift+Tab')
  await expect(dialog.getByRole('button', { name: 'Close' })).toBeFocused()
  await page.keyboard.press('Tab')
  await expect(span).toBeFocused()

  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  await expect(trigger).toBeFocused()
})

test('the rail verbs are reached and revealed by Tab alone', async ({ page }) => {
  await stubApi(page)
  await stubDrive(page)
  await signedIn(page)
  await page.goto('/settings/styling/editor')
  await hydrated(page)

  const controls = page.locator('[data-style-controls="nav-item"]').first()
  await expect(controls).toHaveCSS('opacity', '0')

  await tabUntil(
    page,
    () => document.activeElement?.closest('[data-style-controls="nav-item"]') !== null,
    'the rail verbs',
  )
  await expect(page.locator('[data-style-controls="nav-item"]:has(:focus)')).toHaveCount(1)
  await expectRevealed(page.locator('[data-style-controls="nav-item"]:has(:focus)'))

  // Pin and Hide are both in the group, so the second Tab is Hide.
  await expect(page.locator('button:focus')).toHaveAttribute(
    'title',
    'Pin this entry to the top of its rail',
  )
  if ((await page.locator('[data-style-controls="nav-item"]:has(:focus) button').count()) > 1) {
    await page.keyboard.press('Tab')
    await expect(page.locator('button:focus')).toHaveAttribute('title', 'Hide this entry')
  }
})

test('the frame Home link is reached and revealed by Tab alone', async ({ page }) => {
  await stubApi(page)
  await page.goto('/')
  await hydrated(page)

  await tabUntil(
    page,
    () =>
      document.activeElement?.tagName === 'A' &&
      document.activeElement.textContent?.trim() === 'Home',
    'the frame Home link',
  )
  const home = page.locator('a:focus')
  await expect(home).toHaveAttribute('href', '/')
  await expectRevealed(home)
})

test('the status Original link is reached and revealed by Tab alone', async ({ page }) => {
  await stubApi(page, {
    statuses: [status({ url: 'https://stub.instance/@ada/100' })],
  })
  await signedIn(page)
  await page.goto('/')
  await hydrated(page)

  await tabUntil(
    page,
    () =>
      document.activeElement?.tagName === 'A' &&
      document.activeElement.getAttribute('title') === 'Open this post on its own instance',
    'the status Original link',
  )
  const original = page.locator('a:focus')
  await expect(original).toHaveText('Original')
  await expectRevealed(original)
})
