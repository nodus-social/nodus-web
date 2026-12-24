//! Account badges and local profile tags: remote Misskey roles render (including
//! age-gate badges), local tags are edited as chips, and a tags save replaces only
//! the tag list through the SDK's JSON profile update.

import { expect, test } from '@playwright/test'

import { CORS, account, hydrated, role, signedIn, status, stubApi } from '../fixtures.mjs'

const VERIFY = '**/api/v1/accounts/verify_credentials'
const ACCOUNT = /\/api\/v1\/accounts\/(?!verify_credentials$)[^/]+$/
const CREDENTIALS = '**/api/v1/accounts/update_credentials'

/**
 * Serve the account document with `roles` everywhere the profile reads it, and let the
 * credential write store a new local tag list and answer with the resulting roles.
 */
async function roleAccountStub(page, { base = account, roles = [] } = {}) {
  const stored = { roles: [...roles], writes: [] }
  const tagged = () => ({ ...base, roles: stored.roles })
  await page.route(ACCOUNT, (route) =>
    route.fulfill({ headers: CORS, json: tagged() }),
  )
  await page.route(VERIFY, (route) =>
    route.fulfill({ headers: CORS, json: tagged() }),
  )
  await page.route(CREDENTIALS, (route) => {
    if (route.request().method() !== 'PATCH') return route.fallback()
    const body = route.request().postDataJSON()
    stored.writes.push(body)
    if (Array.isArray(body.tags)) {
      stored.roles = body.tags.map((name) =>
        role(name, { color: null, icon_url: null, description: '', badge: true }),
      )
    }
    return route.fulfill({ headers: CORS, json: tagged() })
  })
  return stored
}

/**
 * Every matching chip must fit inside the viewport, and the page itself must not widen
 * horizontally: a long unbroken role name or tag must truncate inside its chip.
 */
async function expectNoHorizontalOverflow(page, selector) {
  const metrics = await page.evaluate((query) => {
    const width = window.innerWidth
    const boxes = [...document.querySelectorAll(query)].map((element) => {
      const rect = element.getBoundingClientRect()
      return {
        left: rect.left,
        right: rect.right,
        text: (element.textContent ?? '').trim().slice(0, 40),
      }
    })
    return { width, body: document.body.scrollWidth, boxes }
  }, selector)
  expect(metrics.boxes.length, 'the selector matched no chips').toBeGreaterThan(0)
  expect(metrics.body).toBeLessThanOrEqual(metrics.width + 1)
  for (const box of metrics.boxes) {
    expect(box.left, `${box.text} starts off the left edge`).toBeGreaterThanOrEqual(-1)
    expect(box.right, `${box.text} overflows the viewport`).toBeLessThanOrEqual(metrics.width + 1)
  }
}

test('remote account badges render on the profile and a status header, including age gates', async ({
  page,
}) => {
  const remote = {
    ...account,
    acct: 'ada@remote.example',
    roles: [
      role('Member'),
      role('Artist', { color: '#ff0000', description: 'Draws things' }),
      role('18+', { color: '#ff0000', description: 'Adults only' }),
      role('crossed-18', { description: 'Crossed 18' }),
      role('Moderator', { badge: false, description: 'Guides the community' }),
    ],
  }
  await stubApi(page, { statuses: [status({ account: remote })], notifications: [] })
  await roleAccountStub(page, { base: remote, roles: remote.roles })
  await signedIn(page)

  await page.goto('/home')
  await hydrated(page)
  const header = page.locator('li.card header').first()
  await expect(header.getByText('18+', { exact: true })).toBeVisible()
  await expect(header.getByText('crossed-18', { exact: true })).toBeVisible()

  await page.goto(`/accounts/${account.id}`)
  await hydrated(page)
  const badges = page.locator('[data-profile-badges]')
  await expect(badges).toBeVisible()
  const ageGate = badges.locator('[data-role-chip]').filter({ hasText: /^18\+$/ })
  await expect(ageGate).toBeVisible()
  await expect(ageGate).toHaveAttribute('title', 'Adults only')
  await expect(badges.getByText('crossed-18', { exact: true })).toBeVisible()
  const roles = page.locator('[data-profile-roles]')
  const moderator = roles.locator('[data-role-chip]').filter({ hasText: 'Moderator' })
  await expect(moderator).toBeVisible()
  await expect(moderator).toHaveAttribute('title', 'Guides the community')
  await expect(moderator).toHaveAttribute('aria-label', 'Moderator: Guides the community')
})

test('local tags initialise from roles, validate, save the tags-only body, and clear', async ({
  page,
}) => {
  await stubApi(page, { notifications: [] })
  const stored = await roleAccountStub(page, {
    roles: [role('Rust'), role('Art')],
  })
  await signedIn(page)
  await page.goto('/settings/profile')
  await hydrated(page)

  const editor = page.locator('[data-profile-tags][data-tags-editable="true"]')
  await expect(editor).toBeVisible()
  await expect(editor.locator('[data-profile-tag]')).toHaveCount(2)
  await expect(editor.getByText('Rust', { exact: true })).toBeVisible()
  await expect(editor.getByText('Art', { exact: true })).toBeVisible()

  // A tag over the instance's 32-character limit is refused before a request.
  const input = editor.getByLabel('Add a tag')
  await input.fill('a'.repeat(33))
  await editor.getByRole('button', { name: 'Add tag' }).click()
  await expect(editor.getByRole('alert')).toContainText('32 characters')
  expect(stored.writes).toEqual([])

  await editor.getByRole('button', { name: 'Remove tag Art' }).click()
  await input.fill('Crafts')
  await editor.getByRole('button', { name: 'Add tag' }).click()
  await expect(editor.locator('[data-profile-tag]')).toHaveCount(2)
  await expect(editor.getByText('Crafts', { exact: true })).toBeVisible()

  await editor.getByRole('button', { name: 'Save tags' }).click()
  await expect(editor.getByRole('status')).toHaveText('Saved.')
  expect(stored.writes).toEqual([{ tags: ['Rust', 'Crafts'] }])

  // Removing every tag and saving sends an explicit empty list to clear them.
  await editor.getByRole('button', { name: 'Remove tag Rust' }).click()
  await editor.getByRole('button', { name: 'Remove tag Crafts' }).click()
  await editor.getByRole('button', { name: 'Save tags' }).click()
  await expect(editor.getByRole('status')).toHaveText('Saved.')
  await expect(editor.locator('[data-profile-tag]')).toHaveCount(0)
  expect(stored.writes).toEqual([{ tags: ['Rust', 'Crafts'] }, { tags: [] }])
})

test('a remote account gets a read-only tag explanation in Settings with no editor', async ({
  page,
}) => {
  const longBadge = 'R'.repeat(48)
  const remote = {
    ...account,
    acct: 'ada@remote.example',
    roles: [
      role('18+', { color: '#ff0000', description: 'Adults only' }),
      role(longBadge),
    ],
  }
  await stubApi(page, { notifications: [] })
  await roleAccountStub(page, { base: remote, roles: remote.roles })
  await signedIn(page)
  await page.goto('/settings/profile')
  await hydrated(page)

  const readOnly = page.locator('[data-profile-tags][data-tags-editable="false"]')
  await expect(readOnly).toBeVisible()
  await expect(readOnly).toContainText('can only be edited on local accounts')
  await expect(readOnly.locator('[data-readonly-tag]')).toHaveCount(2)
  await expect(readOnly.getByText('18+', { exact: true })).toBeVisible()
  await expect(readOnly.getByText(longBadge, { exact: true })).toBeVisible()
  await expectNoHorizontalOverflow(page, '[data-readonly-tag]')
  await expect(readOnly.getByLabel('Add a tag')).toHaveCount(0)
  await expect(readOnly.getByRole('button', { name: 'Save tags' })).toHaveCount(0)
})

test('local tags and profile badges clip long names without widening a narrow page', async ({
  page,
}) => {
  const tags = ['W'.repeat(32), 'M'.repeat(32), 'Badge'.repeat(8)]
  await stubApi(page, { notifications: [] })
  await roleAccountStub(page, { roles: tags.map((name) => role(name)) })
  await signedIn(page)

  await page.goto('/settings/profile')
  await hydrated(page)
  const editor = page.locator('[data-profile-tags][data-tags-editable="true"]')
  await expect(editor.locator('[data-profile-tag]')).toHaveCount(3)
  await expect(editor.getByText(tags[0], { exact: true })).toBeVisible()
  await expectNoHorizontalOverflow(page, '[data-profile-tag]')

  await page.goto(`/accounts/${account.id}`)
  await hydrated(page)
  const badges = page.locator('[data-profile-badges]')
  await expect(badges).toHaveAttribute('data-local-account', 'true')
  await expect(badges.locator('[data-role-chip]')).toHaveCount(3)
  await expect(badges.getByText(tags[2], { exact: true })).toBeVisible()
  await expectNoHorizontalOverflow(page, '[data-profile-badges] [data-role-chip]')
})

test('a notification row paints the actor’s badge roles, prioritising age gates', async ({
  page,
}) => {
  const actor = {
    ...account,
    id: '2',
    acct: 'bob@remote.example',
    display_name: 'Bob',
    roles: [
      role('Writer'),
      role('Artist'),
      role('18+', { description: 'Adults only' }),
      role('Member'),
    ],
  }
  const notice = {
    id: '9001',
    type: 'follow',
    created_at: '2026-11-07T12:00:00.000Z',
    account: actor,
    status: null,
  }
  await stubApi(page, { notifications: [notice] })
  await signedIn(page)
  await page.goto('/notifications')
  await hydrated(page)

  const row = page.locator('[data-notice-kind="follow"]')
  await expect(row).toBeVisible()
  const chips = row.locator('[data-role-chip]')
  await expect(chips).toHaveCount(2)
  await expect(chips.first()).toHaveText('18+')
  await expect(chips.first()).toHaveAttribute('title', 'Adults only')
  await expect(chips.nth(1)).toHaveText('Writer')
  const overflow = row.locator('[data-role-overflow]')
  await expect(overflow).toHaveText('+2')
  await expect(overflow).toHaveAttribute('title', '2 more: Artist, Member')
  await expectNoHorizontalOverflow(
    page,
    '[data-notice-kind="follow"] [data-role-chip], [data-notice-kind="follow"] [data-role-overflow]',
  )
})
