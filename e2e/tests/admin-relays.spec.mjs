//! Relays: the servers this instance forwards its public posts to.
//!
//! The stub holds the subscription list as the instance would: a POST appends a row still
//! `pending`, a DELETE removes it, and the screen is expected to show both without a second
//! read. The refusals are the backend's own sentences, because those are written for a
//! moderator to read and the screen must not replace them with a status code.

import { expect, test } from '@playwright/test'

import { adminApi, granted, hydrated, signedIn, status, stubApi } from '../fixtures.mjs'

const CORS = {
  'access-control-allow-origin': '*',
  'access-control-allow-headers': '*',
  'access-control-allow-methods': 'GET, POST, DELETE, OPTIONS',
}

/** One server-sent frame, as the live stream writes it. */
function sse(event, data) {
  return `event: ${event}\ndata: ${JSON.stringify(data)}\n\n`
}

/** A finished SSE answer, so the client reads the frame and keeps its handlers. */
function stream(body) {
  return {
    status: 200,
    headers: {
      ...CORS,
      'content-type': 'text/event-stream',
      'cache-control': 'no-cache',
    },
    body,
  }
}

/** Moves in-app, the way a link does, without replacing the document. */
async function inApp(page, path) {
  await page.evaluate((target) => {
    window.history.pushState({}, '', target)
    window.dispatchEvent(new PopStateEvent('popstate'))
  }, path)
}

/** Uncaught browser errors, including the WASM panic hook's report. */
function watchCrashes(page) {
  const crashes = []
  page.on('pageerror', (error) => crashes.push(String(error)))
  page.on('console', (message) => {
    if (message.type() === 'error' && /panicked|RuntimeError|unreachable/i.test(message.text())) {
      crashes.push(message.text())
    }
  })
  return crashes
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

test('a relay that moves from pending to accepted repaints its badge', async ({ page }) => {
  await stubApi(page)
  await adminApi(page)
  const pending = relay({ id: 'r1', state: 'pending' })
  const state = await stubRelays(page, { relays: [pending] })
  let held
  await page.route('**/api/v1/streaming**', (route) => {
    held = route
  })
  await signedIn(page)
  await granted(page)
  await page.goto('/admin/relays')
  await hydrated(page)

  const row = page.getByRole('listitem').filter({ hasText: pending.inbox_url })
  await expect(row.getByTestId('relay-state')).toHaveText('Pending')
  await expect.poll(() => Boolean(held), { timeout: 5000 }).toBe(true)

  // The instance accepted the same relay; a live frame makes the screen re-read its list.
  state.relays[0] = relay({ id: pending.id, inbox_url: pending.inbox_url, state: 'accepted' })
  await held.fulfill(stream(sse('update', status())))

  await expect(row.getByTestId('relay-state')).toHaveText('Accepted')
  await expect(row.getByTestId('relay-state')).toHaveClass(/badge-success/)
})

test('leaving while an add is in flight does not crash when the answer lands', async ({ page }) => {
  const crashes = watchCrashes(page)
  await stubApi(page)
  await adminApi(page)
  const state = await stubRelays(page)
  let held
  await page.route('**/api/v1/admin/relays', (route) => {
    if (route.request().method() === 'POST') {
      held = route
      return
    }
    return route.fallback()
  })
  await signedIn(page)
  await granted(page)
  await page.goto('/admin/relays')
  await hydrated(page)

  await page.getByLabel('Relay inbox URL').fill('https://relay.example/inbox')
  await page.getByRole('button', { name: 'Add relay' }).click()
  await expect.poll(() => Boolean(held), { timeout: 5000 }).toBe(true)

  await inApp(page, '/admin/overview')
  await expect(page.locator('nav[aria-label="Administration"] a[href="/admin/overview"]')).toHaveAttribute(
    'aria-current',
    'page',
  )

  // The component that started the write is gone; its continuation must drop the answer.
  const created = relay({ id: 'r1', inbox_url: 'https://relay.example/inbox' })
  state.relays.push(created)
  await held.fulfill({ status: 201, headers: CORS, json: created })
  await page.waitForTimeout(250)
  expect(crashes, crashes.join('\n')).toEqual([])

  await inApp(page, '/admin/relays')
  await expect(page.getByRole('heading', { name: 'Relays' })).toBeVisible()
  await expect(page.getByTestId('relay-state')).toHaveText('Pending')
})

test('leaving while a removal is in flight does not crash when the answer lands', async ({ page }) => {
  const crashes = watchCrashes(page)
  await stubApi(page)
  await adminApi(page)
  const existing = relay({ id: 'r1', state: 'accepted' })
  const state = await stubRelays(page, { relays: [existing] })
  let held
  await page.route('**/api/v1/admin/relays/*', (route) => {
    if (route.request().method() === 'DELETE') {
      held = route
      return
    }
    return route.fallback()
  })
  await signedIn(page)
  await granted(page)
  await page.goto('/admin/relays')
  await hydrated(page)

  const row = page.getByRole('listitem').filter({ hasText: existing.inbox_url })
  await expect(row.getByTestId('relay-state')).toHaveText('Accepted')
  await row.getByRole('button', { name: `Remove relay ${existing.inbox_url}` }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Remove relay' }).click()
  await expect.poll(() => Boolean(held), { timeout: 5000 }).toBe(true)

  await inApp(page, '/admin/overview')
  await expect(page.locator('nav[aria-label="Administration"] a[href="/admin/overview"]')).toHaveAttribute(
    'aria-current',
    'page',
  )

  state.relays = []
  await held.fulfill({ headers: CORS, json: existing })
  await page.waitForTimeout(250)
  expect(crashes, crashes.join('\n')).toEqual([])

  await inApp(page, '/admin/relays')
  await expect(page.getByText('This instance relays to no servers')).toBeVisible()
})
