//! The account's own pictures, as Settings edits them, and the line to the profile's banners.
//!
//! A profile picture and the account banner are account media: an upload to the media
//! endpoint, then a credentials patch naming the attachment. A published profile banner is
//! session artwork, edited in the style editor. The profile itself now offers one door into
//! Settings and no controls, so this spec drives the Settings card and checks that the
//! profile stays free of the pictures it used to carry. The stubs below count the two
//! writes separately so a control that reaches for the wrong one fails.

import { expect, test } from '@playwright/test'

import { CORS, account, otherAccount, hydrated, signedIn, stubApi } from '../fixtures.mjs'

const UPLOAD = '**/api/v2/media'
const CREDENTIALS = '**/api/v1/accounts/update_credentials'
const STRANGER = '**/api/v1/accounts/2'

/**
 * Answers the media upload, the credentials patch, and a stranger's account read.
 *
 * `stubApi` registers its catch-all first; every route here is added afterwards, so it is
 * consulted before that catch-all and before the fixture's generic account read.
 */
async function mediaStub(page, { refusal = null } = {}) {
  const counts = { uploads: 0, patches: 0, patched: [] }
  await page.route(UPLOAD, async (route) => {
    if (route.request().method() !== 'POST') return route.fallback()
    counts.uploads += 1
    return route.fulfill({
      headers: CORS,
      json: { id: '9001', type: 'image', url: 'https://files.example/uploaded.png' },
    })
  })
  await page.route(STRANGER, (route) =>
    route.fulfill({ headers: CORS, json: otherAccount }),
  )
  await page.route(CREDENTIALS, async (route) => {
    if (route.request().method() !== 'PATCH') return route.fallback()
    counts.patches += 1
    counts.patched.push(route.request().postData() ?? '')
    if (refusal) {
      return route.fulfill({
        status: 422,
        headers: CORS,
        json: { error: refusal },
      })
    }
    return route.fulfill({
      headers: CORS,
      json: { ...account, avatar: 'https://files.example/uploaded.png' },
    })
  })
  return counts
}

async function ownProfile(page) {
  await signedIn(page)
  await page.goto(`/accounts/${account.id}`)
  await hydrated(page)
}

/** The settings section that owns both pictures, after the shell has hydrated. */
async function settingsProfile(page) {
  await signedIn(page)
  await page.goto('/settings/profile')
  await hydrated(page)
}

test("the profile offers one door and the pictures live in Settings", async ({ page }) => {
  await stubApi(page, { notifications: [] })
  await mediaStub(page)
  await ownProfile(page)

  for (const label of [
    'Change profile picture',
    'Change header image',
    'Add a left side banner',
    'Add a right side banner',
  ]) {
    await expect(page.getByRole('button', { name: label })).toHaveCount(0)
  }
  // The door names both surfaces in one link: Settings → Profile owns the account pictures
  // card and the Profile banners card. A second anchor into the style editor would skip the
  // settings section, which is the contract's "at most one link".
  const door = page.locator('[data-profile-owner-door]')
  await expect(door).toBeVisible()
  await expect(door.locator('a')).toHaveCount(1)
  await expect(door.locator('a[href="/settings/profile"]')).toBeVisible()

  // A stranger's profile has no door at all.
  await page.goto('/accounts/2')
  await hydrated(page)
  await expect(page.locator('[data-profile-owner-door]')).toHaveCount(0)
})

test('Settings offers both pictures and names the account banner as one', async ({ page }) => {
  await stubApi(page, { notifications: [] })
  await mediaStub(page)
  await settingsProfile(page)

  await expect(page.getByText('Change profile picture', { exact: true })).toBeVisible()
  await expect(page.getByText('Change account banner', { exact: true })).toBeVisible()
  await expect(page.getByText('Profile banners', { exact: true })).toBeVisible()
})

test('a profile picture uploads once and patches the credentials once', async ({ page }) => {
  await stubApi(page, { notifications: [] })
  const counts = await mediaStub(page)
  await settingsProfile(page)

  const chooser = page.waitForEvent('filechooser')
  await page.getByText('Change profile picture', { exact: true }).click()
  await (await chooser).setFiles({
    name: 'avatar.png',
    mimeType: 'image/png',
    buffer: Buffer.from('not really a png, but the stub does not care'),
  })

  await expect(page.getByRole('status')).toHaveText('Profile picture updated.')
  expect(counts.uploads).toBe(1)
  expect(counts.patches).toBe(1)
  // The credentials form names the attachment the upload returned, as the SDK encodes
  // it: `avatar=<id>` in an `application/x-www-form-urlencoded` body.
  const patched = new URLSearchParams(counts.patched[0])
  expect(patched.get('avatar')).toBe('9001')
})

test('cancelling the file dialog sends nothing', async ({ page }) => {
  await stubApi(page, { notifications: [] })
  const counts = await mediaStub(page)
  await settingsProfile(page)

  const chooser = page.waitForEvent('filechooser')
  await page.getByText('Change account banner', { exact: true }).click()
  await (await chooser).setFiles([])
  await page.waitForTimeout(500)

  expect(counts.uploads).toBe(0)
  expect(counts.patches).toBe(0)
})

test('a refused credentials patch shows its message beside the controls', async ({ page }) => {
  await stubApi(page, { notifications: [] })
  await mediaStub(page, { refusal: 'The instance refused that picture.' })
  await settingsProfile(page)

  const chooser = page.waitForEvent('filechooser')
  await page.getByText('Change profile picture', { exact: true }).click()
  await (await chooser).setFiles({
    name: 'avatar.png',
    mimeType: 'image/png',
    buffer: Buffer.from('not really a png, but the stub does not care'),
  })

  await expect(page.getByRole('alert')).toContainText('The instance refused that picture.')
})
