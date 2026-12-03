//! Relays: the servers this instance forwards its public posts to.
//!
//! The stub holds the subscription list as the instance would: a POST appends a row still
//! `pending`, a DELETE removes it, and the screen is expected to show both without a second
//! read. The refusals are the backend's own sentences, because those are written for a
//! moderator to read and the screen must not replace them with a status code.

import { expect, test } from '@playwright/test'

import { adminApi, granted, hydrated, signedIn, stubApi } from '../fixtures.mjs'

const CORS = {
  'access-control-allow-origin': '*',
  'access-control-allow-headers': '*',
  'access-control-allow-methods': 'GET, POST, DELETE, OPTIONS',
}

/** One relay, in the shape `GET /api/v1/admin/relays` answers. */
function relay({ id = 'r1', inbox_url = 'https://relay.example/inbox', state = 'pending' } = {}) {
  return {
    id,
    inbox_url,
    state,
    follow_activity_id: `https://nodus.example/activities/${id}`,
    created_at: '2026-12-01T09:00:00.000Z',
    updated_at: '2026-12-01T09:00:00.000Z',
  }
}

/**
 * A whole stub relay list, and the calls it received.
 *
 * The list is the test's, not the browser's: a subscribe appends the row the API would
 * create, and a delete takes it back out, so "empty again" is measured rather than assumed.
 */
async function stubRelays(page, { relays = [], refusal = null } = {}) {
  const state = { relays: [...relays], calls: [] }

  await page.route('**/api/v1/admin/relays**', (route) => {
    const request = route.request()
    const method = request.method()
    if (method === 'OPTIONS') {
      return route.fulfill({ status: 204, headers: CORS })
    }
    const path = new URL(request.url()).pathname.replace(/^\/api\/v1\/admin\/relays/, '')
    const body = request.postData() ?? ''

    if (path === '' && method === 'GET') {
      state.calls.push({ method, path })
      return route.fulfill({ headers: CORS, json: state.relays })
    }

    if (path === '' && method === 'POST') {
      state.calls.push({ method, path, body })
      if (refusal) {
        return route.fulfill({ status: 422, headers: CORS, json: { error: refusal } })
      }
      const parsed = JSON.parse(body)
      const row = relay({
        id: `r${state.relays.length + 1}`,
        inbox_url: parsed.inbox_url,
      })
      state.relays.push(row)
      return route.fulfill({ status: 201, headers: CORS, json: row })
    }

    const one = /^\/([^/]+)$/.exec(path)
    if (one && method === 'DELETE') {
      state.calls.push({ method, path })
      const held = state.relays.find((row) => row.id === one[1])
      if (!held) {
        return route.fulfill({
          status: 404,
          headers: CORS,
          json: { error: 'that relay is not subscribed' },
        })
      }
      state.relays = state.relays.filter((row) => row.id !== one[1])
      return route.fulfill({ headers: CORS, json: held })
    }

    return route.fulfill({
      status: 404,
      headers: CORS,
      json: { error: `no relay route for ${method} ${path}` },
    })
  })

  return state
}

/** Open the relays screen with a signed-in administrator and its stub in place. */
async function openRelays(page, options = {}) {
  await stubApi(page)
  await adminApi(page)
  const state = await stubRelays(page, options)
  await signedIn(page)
  await granted(page)
  await page.goto('/admin/relays')
  await hydrated(page)
  return state
}

test('an operator adds an inbox, sees it pending, then removes it after confirming', async ({
  page,
}) => {
  const state = await openRelays(page)

  await expect(page.getByRole('heading', { name: 'Relays' })).toBeVisible()
  await expect(page.getByText('This instance relays to no servers')).toBeVisible()

  await page.getByLabel('Relay inbox URL').fill('https://relay.example/inbox')
  await page.getByRole('button', { name: 'Add relay' }).click()

  const row = page.getByRole('listitem').filter({ hasText: 'https://relay.example/inbox' })
  await expect(row).toBeVisible()
  await expect(row.getByTestId('relay-state')).toHaveText('Pending')
  expect(state.calls.filter((call) => call.method === 'POST')).toHaveLength(1)

  await row.getByRole('button', { name: 'Remove relay https://relay.example/inbox' }).click()

  const dialog = page.getByRole('dialog')
  await expect(dialog).toBeVisible()
  // A dialog that names the relay and says what removal does, not a bare "Are you sure?".
  await expect(dialog).toContainText('Remove this relay?')
  await expect(dialog).toContainText('https://relay.example/inbox')
  await expect(dialog).toContainText('deleted from this instance')

  await dialog.getByRole('button', { name: 'Remove relay' }).click()

  await expect(page.getByText('This instance relays to no servers')).toBeVisible()
  await expect(page.getByRole('dialog')).toHaveCount(0)
  expect(state.relays).toHaveLength(0)
  expect(state.calls.filter((call) => call.method === 'DELETE')).toHaveLength(1)
})

test('a refused inbox shows the sentence the instance wrote', async ({ page }) => {
  const sentence = 'a relay inbox is a full https URL, like https://relay.example/inbox'
  const state = await openRelays(page, { refusal: sentence })

  await page.getByLabel('Relay inbox URL').fill('relay.example')
  await page.getByRole('button', { name: 'Add relay' }).click()

  const alert = page.getByRole('alert')
  await expect(alert).toContainText(sentence)
  // The transport's "instance returned 422:" is not part of the answer a moderator reads.
  await expect(alert).not.toContainText('instance returned')
  await expect(page.getByText('This instance relays to no servers')).toBeVisible()
  expect(state.relays).toHaveLength(0)
})

test('a non-staff account is never shown the relays screen', async ({ page }) => {
  await stubApi(page, { role: 'none' })
  const state = await stubRelays(page)
  await signedIn(page)
  await page.goto('/admin/relays')
  await hydrated(page)

  await expect(page.getByText(/does not make your account staff/)).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Relays' })).toHaveCount(0)
  await expect(page.getByText('This instance relays to no servers')).toHaveCount(0)
  // Nothing behind the gate is read for an account the instance does not call staff.
  expect(state.calls).toHaveLength(0)
})
