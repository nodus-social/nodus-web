//! Handles as the reader sees them: one leading `@`, and a local link written bare.
//!
//! A signed-in browser resolves a bare `/@name` at the session's instance, so a link to an
//! account of that instance is written bare while an account of any other instance keeps
//! the host in the path. The settings cards print the same handles behind one `@`, whatever
//! the browser stored (a bare name, or one that already carries a host and an `@`).

import { expect, test } from '@playwright/test'

import {
  CORS,
  HOST,
  account,
  hydrated,
  notification,
  signedIn,
  status,
  stubApi,
} from '../fixtures.mjs'

/** The instance the reader is signed in on when it is not the one serving the app. */
const REMOTE = 'remote.test'

/** One account of another instance, for the links that must keep its host. */
const OTHER = { ...account, id: '7', acct: 'bob@remote.example', display_name: 'Bob' }

/** A settings card, named by the heading `Panel` draws its title in. */
function card(page, title) {
  return page
    .locator('section.card')
    .filter({ has: page.getByRole('heading', { level: 2, name: title, exact: true }) })
}

/** The accounts a search answers, as `/api/v2/search` sends them. */
async function searchAnswers(page, accounts) {
  await page.route('**/api/v2/search**', (route) =>
    route.fulfill({ headers: CORS, json: { accounts, statuses: [], hashtags: [] } }),
  )
}

test('a local session writes bare links to its own instance and names the others', async ({
  page,
}) => {
  await stubApi(page, {
    statuses: [
      status(),
      status({ id: '101', content: '<p>From another instance.</p>', account: OTHER }),
    ],
  })
  await signedIn(page)
  await page.goto('/home')
  await hydrated(page)

  const mine = page.locator('li.card').filter({ hasText: 'Hello from the fixture.' })
  await expect(mine.locator('header a').first()).toHaveAttribute('href', '/@ada')
  await expect(mine.locator('header a').last()).toHaveAttribute('href', '/@ada/100')

  // This instance's own account is what a bare handle resolves to here; an account of
  // another instance would point at the wrong server without its host.
  const theirs = page.locator('li.card').filter({ hasText: 'From another instance.' })
  await expect(theirs.locator('header a').first()).toHaveAttribute('href', '/@bob@remote.example')
  await expect(theirs.locator('header a').last()).toHaveAttribute(
    'href',
    '/@bob@remote.example/101',
  )
})

test('search results write bare links to this instance and keep the other hosts', async ({
  page,
}) => {
  await stubApi(page)
  await signedIn(page)
  await searchAnswers(page, [
    { ...account, id: '1', acct: 'ada' },
    { ...account, id: '2', acct: `ada@${HOST}` },
    OTHER,
  ])
  await page.goto('/search?q=ada')
  await hydrated(page)

  const rows = page.locator('main li.card a')
  // The second account names this instance in its acct; the rule is the same, so it is bare
  // too rather than adding a host the reader is already on.
  await expect(rows.nth(0)).toHaveAttribute('href', '/@ada')
  await expect(rows.nth(1)).toHaveAttribute('href', '/@ada')
  await expect(rows.nth(2)).toHaveAttribute('href', '/@bob@remote.example')
  await expect(page.locator('main')).toContainText('@ada@stub.instance')
  await expect(page.locator('main')).not.toContainText('@@')
})

test('a remote session keeps the deployment host on its accounts in search results', async ({
  page,
}) => {
  await stubApi(page)
  await signedIn(page, { host: REMOTE })
  await searchAnswers(page, [
    { ...account, id: '1', acct: 'ada' },
    { ...account, id: '2', acct: `ada@${HOST}` },
  ])
  await page.goto('/search?q=ada')
  await hydrated(page)

  // A bare `/@ada` resolves at the session's instance, so an account of the deployment
  // host has to keep the host it belongs to.
  const rows = page.locator('main li.card a')
  await expect(rows.nth(0)).toHaveAttribute('href', '/@ada')
  await expect(rows.nth(1)).toHaveAttribute('href', `/@ada@${HOST}`)
})

test('notifications link the actor bare on the session instance and name the others', async ({
  page,
}) => {
  await stubApi(page, {
    notifications: [
      notification({ id: '5001' }),
      {
        ...notification({ id: '5002' }),
        account: OTHER,
        status: status({ id: '400', account: OTHER }),
      },
    ],
  })
  await signedIn(page)
  await page.goto('/notifications')
  await hydrated(page)

  const mine = page.locator('[data-notice-id="5001"]')
  await expect(mine.locator('a.avatar')).toHaveAttribute('href', '/@ada')
  await expect(mine.locator('a.font-semibold')).toHaveAttribute('href', '/@ada')
  await expect(mine.getByRole('link', { name: 'View post' })).toHaveAttribute('href', '/@ada/100')

  const theirs = page.locator('[data-notice-id="5002"]')
  await expect(theirs.locator('a.avatar')).toHaveAttribute('href', '/@bob@remote.example')
  await expect(theirs.locator('a.font-semibold')).toHaveAttribute('href', '/@bob@remote.example')
  await expect(theirs.getByRole('link', { name: 'View post' })).toHaveAttribute(
    'href',
    '/@bob@remote.example/400',
  )
})

test('a list roster prints every handle behind exactly one @', async ({ page }) => {
  await stubApi(page)
  await page.route('**/api/v1/lists', (route) =>
    route.fulfill({ headers: CORS, json: [{ id: '41', title: 'Friends' }] }),
  )
  await page.route('**/api/v1/lists/41/accounts**', (route) =>
    route.fulfill({ headers: CORS, json: [{ ...account, id: '1', acct: 'ada' }, OTHER] }),
  )
  await signedIn(page)
  await page.goto('/lists/41')
  await hydrated(page)

  const roster = page.locator('main ul').filter({ has: page.locator('li.badge') })
  await expect(roster.locator('li.badge > span')).toHaveText(['@ada', '@bob@remote.example'])
})

test('the settings cards print every handle behind exactly one @', async ({ page }) => {
  await stubApi(page)
  // An account the browser stored with a host of its own: the card has to print that host
  // once, behind one `@`, without turning the leading `@` into two.
  await signedIn(page, { acct: '@ada@stub.instance' })
  await page.goto('/settings/account')
  await hydrated(page)

  // The session card prints the handle the instance answered for the reader, which is bare
  // for an account of its own instance.
  await expect(card(page, 'Session').locator('dd').nth(1)).toHaveText('@ada')
  await expect(card(page, 'Accounts').locator('li span.text-sm')).toHaveText(['@ada@stub.instance'])
  expect(await page.locator('main').innerText()).not.toContain('@@')
})

test('a stored handle that already carries an @ prints behind one @', async ({ page }) => {
  await stubApi(page)
  await signedIn(page, { acct: '@@ada' })
  await page.goto('/settings/account')
  await hydrated(page)

  await expect(card(page, 'Accounts').locator('li span.text-sm')).toHaveText(['@ada'])
  expect(await page.locator('main').innerText()).not.toContain('@@')
})
