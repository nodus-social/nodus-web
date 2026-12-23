//! Account switching: the account on screen, its aliases and its notifications.
//!
//! Two identities on two instances in one browser. A switch is a pointer move in the SDK
//! registry rather than a reload, so every read a screen made for the account that left has
//! to be dropped as the switch happens: a card that kept the previous account's aliases
//! would send its `DELETE` to the other account's instance, and a page that kept its
//! notifications would show one reader what the instance told another.

import { expect, test } from '@playwright/test'

import {
  ACCOUNT_ID,
  CORS,
  HOST,
  TOKEN,
  account,
  hydrated,
  notification,
  sessionRecord,
  stubApi,
} from '../fixtures.mjs'

/** The second identity: an account of its own, on an instance of its own. */
const OTHER = { host: 'mastodon.example', token: 'other-token', id: '9', acct: 'bea' }

/** One alias as `/api/v1/accounts/aliases` answers it: resolved to the account it names. */
function alias(id, acct) {
  return { id, accounts: [{ ...account, id, acct, display_name: acct }] }
}

/**
 * Seeds two identities with the first one active.
 *
 * The sign-in record and the switcher's list are the two places a browser remembers an
 * account, and they are written in the formats `bridge::session` and `bridge::accounts`
 * read back.
 */
async function twoAccounts(page) {
  const stored = [
    { host: HOST, token: TOKEN, id: ACCOUNT_ID, acct: 'ada' },
    OTHER,
  ]
  await page.addInitScript(
    ([records, record]) => {
      localStorage.setItem('nodus.session', record)
      localStorage.setItem('nodus.host', records[0].host)
      localStorage.setItem(
        'nodus.accounts/1',
        [
          'nodus-accounts/1',
          ...records.map((held) => [held.host, held.token, held.id, held.acct].join('\t')),
        ].join('\n'),
      )
      localStorage.setItem('nodus.account', `${records[0].host}|${records[0].id}`)
    },
    [stored, sessionRecord()],
  )
}

/** Moves to `path` the way the in-app links do: a history entry, no document load. */
async function navigate(page, path) {
  await page.evaluate((target) => {
    window.history.pushState({}, '', target)
    window.dispatchEvent(new PopStateEvent('popstate'))
  }, path)
}

test('a switch reads the aliases from the instance now on screen', async ({ page }) => {
  const asked = []
  await stubApi(page)
  // One list per instance, answered by the host the request went to: a read that stayed
  // with the account that left would name its instance in this list, and the card would
  // offer to delete an alias on a server the reader is no longer acting as.
  await page.route('**/api/v1/accounts/aliases**', (route) => {
    if (route.request().method() === 'OPTIONS') {
      return route.fulfill({ status: 204, headers: CORS })
    }
    const host = new URL(route.request().url()).host
    asked.push(host)
    return route.fulfill({
      headers: CORS,
      json: [
        host === OTHER.host
          ? alias('77', 'heir@mastodon.example')
          : alias('11', 'alt@stub.instance'),
      ],
    })
  })
  await twoAccounts(page)
  await page.goto('/settings/account')
  await hydrated(page)

  await expect(page.locator('[data-migration-alias="11"]')).toBeVisible()

  await page.getByRole('button', { name: 'Switch' }).click()

  await expect(page.locator('[data-migration-alias="77"]')).toBeVisible()
  await expect(page.locator('[data-migration-alias="11"]')).toHaveCount(0)
  expect(asked).toEqual([HOST, OTHER.host])
})

test('a switch reads the notifications of the account now on screen', async ({ page }) => {
  const bearers = []
  const hosts = []
  await stubApi(page)
  // The notifications bridge reads each account's list from that account's own instance with
  // its bearer: the host and the token are what tell the two readers apart. A path relative
  // to the page would send both to the app's host, which holds neither token.
  await page.route('**/api/v1/notifications**', (route) => {
    if (route.request().method() === 'OPTIONS') {
      return route.fulfill({ status: 204, headers: CORS })
    }
    const bearer = route.request().headers()['authorization']
    bearers.push(bearer)
    hosts.push(new URL(route.request().url()).host)
    return route.fulfill({
      headers: CORS,
      json: [bearer === `Bearer ${OTHER.token}` ? notification({ id: '6001' }) : notification({ id: '5001' })],
    })
  })
  await twoAccounts(page)
  await page.goto('/notifications')
  await hydrated(page)
  await expect(page.locator('[data-notice-id="5001"]')).toBeVisible()

  await navigate(page, '/settings/account')
  await page.getByRole('button', { name: 'Switch' }).click()
  await navigate(page, '/notifications')

  await expect(page.locator('[data-notice-id="6001"]')).toBeVisible()
  await expect(page.locator('[data-notice-id="5001"]')).toHaveCount(0)
  expect(bearers).toContain(`Bearer ${OTHER.token}`)
  // Each list was asked of the account's own instance, never of the host serving the page.
  expect(hosts).toContain(HOST)
  expect(hosts).toContain(OTHER.host)
  expect(hosts).not.toContain(new URL(page.url()).host)
})
