//! The media library: what each picture is used by, and the one delete.
//!
//! `GET /api/v1/media/library` answers each row with a `usage`, and `DELETE` refuses
//! anything but `none` with a 422 naming what still holds it. These tests make the instance
//! answer four rows — one free, one on a post, one used as a library cover, one that goes
//! stale between the read and the click — and assert that the button exists exactly where
//! the server would accept it and that the refusal lands in the row it happened to.
//!
//! The screen is a tab wherever the handshake publishes `media_library`, and every test
//! here also reaches it by its address — a settings section is always a link, and the direct
//! visit is what a server without the name answers with a sentence instead of a blank page.

import { expect, test } from '@playwright/test'

import { FEATURES, hydrated, signedIn, stubApi } from '../fixtures.mjs'

/** When a picture uploaded three and a half hours ago reads as. */
const UPLOADED = new Date(Date.now() - (3 * 60 + 30) * 60_000).toISOString()

function row(page, description) {
  return page.locator('li').filter({ hasText: description })
}

/** The four rows the library answers, and one delete that the server refuses. */
function library() {
  return {
    unused: {
      id: '7',
      url: 'https://files.example/7.png',
      preview_url: 'https://files.example/7_small.png',
      description: 'A red bicycle',
      created_at: UPLOADED,
      usage: 'none',
      usage_id: null,
      duplicate_of: null,
    },
    used: {
      id: '8',
      url: 'https://files.example/8.png',
      preview_url: 'https://files.example/8_small.png',
      description: 'A green door',
      created_at: UPLOADED,
      usage: 'status',
      usage_id: '100',
      duplicate_of: null,
    },
    cover: {
      id: '10',
      url: 'https://files.example/10.png',
      preview_url: 'https://files.example/10_small.png',
      description: 'A yellow kite',
      created_at: UPLOADED,
      usage: 'library',
      usage_id: '55',
      duplicate_of: null,
    },
    stale: {
      id: '9',
      url: 'https://files.example/9.png',
      preview_url: 'https://files.example/9_small.png',
      description: 'A blue boat',
      created_at: UPLOADED,
      usage: 'none',
      usage_id: null,
      duplicate_of: '7',
    },
  }
}

/**
 * Answer the library routes with the four rows, and record every delete they send.
 *
 * Registered after `stubApi`, so they win over its catch-all: the stub's last word answers
 * `/api/**` with `[]`, which would silently empty the screen.
 */
async function stubLibrary(page) {
  const { unused, used, cover, stale } = library()
  const deletes = []
  await page.route('**/api/v1/media/library**', (route) => {
    const request = route.request()
    if (request.method() === 'DELETE') {
      const path = new URL(request.url()).pathname
      deletes.push(path)
      // The boat has been attached to a post since the read, so the server names what
      // holds it and refuses. Everything else goes, which is what the button promised.
      if (path.endsWith('/9')) {
        return route.fulfill({
          status: 422,
          headers: { 'access-control-allow-origin': '*' },
          json: { error: 'still used by a post' },
        })
      }
      return route.fulfill({ status: 204, headers: { 'access-control-allow-origin': '*' } })
    }
    return route.fulfill({
      headers: { 'access-control-allow-origin': '*' },
      json: { media: [unused, used, cover, stale], limit: 40 },
    })
  })
  return deletes
}

/** Open the screen by its address, with the four rows stubbed. */
async function open(page) {
  await stubApi(page)
  const deletes = await stubLibrary(page)
  await signedIn(page)
  await page.goto('/settings/media')
  await hydrated(page)
  return deletes
}

test('every row shows its picture, description, upload age and use in words', async ({ page }) => {
  await open(page)

  const free = row(page, 'A red bicycle')
  await expect(free.getByRole('img')).toHaveAttribute('src', 'https://files.example/7_small.png')
  await expect(free).toContainText('Uploaded 3h ago')
  await expect(free).toContainText('not used anywhere')

  await expect(row(page, 'A green door')).toContainText('posted')
  await expect(row(page, 'A yellow kite')).toContainText('used as a library cover')
})

test('a used picture offers no delete and says what holds it', async ({ page }) => {
  await open(page)

  const used = row(page, 'A green door')
  await expect(used.getByRole('button', { name: 'Delete' })).toHaveCount(0)
  await expect(used).toContainText('Cannot be deleted: still used by a post.')

  const cover = row(page, 'A yellow kite')
  await expect(cover.getByRole('button', { name: 'Delete' })).toHaveCount(0)
  await expect(cover).toContainText('Cannot be deleted: still used by a library cover.')

  // The free row is the one that offers the button.
  await expect(row(page, 'A red bicycle').getByRole('button', { name: 'Delete' })).toBeVisible()
})

test('the count names the library and the filter narrows it', async ({ page }) => {
  await open(page)

  await expect(page.getByText('4 pictures, 2 unused')).toBeVisible()

  await page.getByRole('button', { name: 'posted', exact: true }).click()
  await expect(page.locator('li').filter({ hasText: 'A green door' })).toBeVisible()
  await expect(page.locator('li').filter({ hasText: 'A red bicycle' })).toHaveCount(0)

  await page.getByRole('button', { name: 'used as a library cover', exact: true }).click()
  await expect(page.locator('li').filter({ hasText: 'A yellow kite' })).toBeVisible()
  await expect(page.locator('li').filter({ hasText: 'A red bicycle' })).toHaveCount(0)

  await page.getByRole('button', { name: 'All', exact: true }).click()
  await expect(page.locator('li').filter({ hasText: 'A red bicycle' })).toBeVisible()
})

test('deleting an unused picture sends the delete and the row goes', async ({ page }) => {
  const deletes = await open(page)

  await row(page, 'A red bicycle').getByRole('button', { name: 'Delete' }).click()

  await expect(row(page, 'A red bicycle')).toHaveCount(0)
  // Still the other three: the deleted row went, the list did not.
  await expect(row(page, 'A green door')).toBeVisible()
  await expect(row(page, 'A yellow kite')).toBeVisible()
  expect(deletes).toEqual(['/api/v1/media/library/7'])
})

test('a delete the server refuses is shown in that row, not as a toast', async ({ page }) => {
  const deletes = await open(page)

  await row(page, 'A blue boat').getByRole('button', { name: 'Delete' }).click()

  // The 422 names what still uses it, and the sentence lands in the row it is about.
  await expect(row(page, 'A blue boat').getByRole('alert')).toHaveText('still used by a post')
  await expect(row(page, 'A blue boat')).toBeVisible()
  // Exactly one alert, in this row: the used rows' own "Cannot be deleted" lines are the
  // static reasons, and a refusal is never repeated anywhere else on the screen.
  await expect(page.getByRole('alert')).toHaveCount(1)
  await expect(page.getByRole('status')).toHaveCount(0)

  expect(deletes).toEqual(['/api/v1/media/library/9'])
})

test('the retired drive address opens the media library', async ({ page }) => {
  await stubApi(page)
  await stubLibrary(page)
  await signedIn(page)
  await page.goto('/drive')
  await hydrated(page)

  await expect(page.getByText('4 pictures, 2 unused')).toBeVisible()
})

test('the settings sidebar offers the media link, and it opens the library', async ({ page }) => {
  await stubApi(page)
  await stubLibrary(page)
  await signedIn(page)
  await page.goto('/settings/account')
  await hydrated(page)

  // Below the wide breakpoint the same links live in a closed disclosure.
  const disclosure = page.locator('details').filter({ hasText: 'Settings sections' })
  if (await disclosure.isVisible()) await disclosure.locator('summary').click()

  const media = page.locator('a[href="/settings/media"]:visible')
  await expect(media).toBeVisible()
  await media.click()
  await hydrated(page)

  await expect(page).toHaveURL(/\/settings\/media$/)
  await expect(page.getByText('4 pictures, 2 unused')).toBeVisible()
})

test('a session that does not publish media_library offers no media link', async ({ page }) => {
  const features = FEATURES.filter((name) => name !== 'media_library')
  await stubApi(page, { features })
  await signedIn(page)
  await page.goto('/settings/account')
  await hydrated(page)

  // Below the wide breakpoint the same links live in a closed disclosure.
  const disclosure = page.locator('details').filter({ hasText: 'Settings sections' })
  if (await disclosure.isVisible()) await disclosure.locator('summary').click()

  await expect(page.locator('a[href="/settings/media"]')).toHaveCount(0)
  await expect(page.locator('a[href^="/settings/"]:visible').first()).toBeVisible()
})
