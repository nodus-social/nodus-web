//! Addresses: a handle opens the profile it names, and a shared post keeps its instance.
//!
//! The profile and status links this site writes are handle addresses (`/@name@host` and
//! `/@name@host/{id}`); the canonical `/accounts/{host}/{name}` and legacy
//! `/status/{host}/{id}` forms have to land too.

import { expect, test } from '@playwright/test'

import { HOST, account, hydrated, signedIn, status, stubApi, stubPublicApi } from '../fixtures.mjs'

/** The instance the reader is signed in on, in the scenario where it is not the deployment. */
const REMOTE = 'remote.test'

test('a handle opens the profile it names, through the public read', async ({ page }) => {
  await stubApi(page)
  await stubPublicApi(page)
  await page.route('**/public-api/account/**/statuses', (route) =>
    route.fulfill({ json: [status()] }),
  )
  const asked = page.waitForRequest(
    (request) => new URL(request.url()).pathname === `/public-api/account/${HOST}/ada`,
  )
  await page.goto(`/@ada@${HOST}`)
  await hydrated(page)

  const request = await asked
  expect(new URL(request.url()).pathname).toBe(`/public-api/account/${HOST}/ada`)
  await expect(page.getByText('Ada').first()).toBeVisible()

  // The profile's cards must keep the instance the URL named: a hostless `/@ada` or
  // `/@ada/100` would point at this origin or lose which instance holds the post.
  const card = page.locator('li.card').filter({ hasText: 'Hello from the fixture.' })
  await expect(card.locator('header a').first()).toHaveAttribute('href', `/@ada@${HOST}`)
  await expect(card.locator('header a').last()).toHaveAttribute(
    'href',
    `/@ada@${HOST}/100`,
  )

  // Following the handle link keeps that handle address in the bar rather than
  // rewriting it to the canonical `/accounts/{host}/{name}` spelling.
  await card.locator('header a').first().click()
  await expect(page).toHaveURL(`/@ada@${HOST}`)
})

test('a shared post link in handle form opens the thread', async ({ page }) => {
  await stubApi(page)
  await stubPublicApi(page)
  const asked = page.waitForRequest((request) =>
    request.url().includes('/public-api/status/'),
  )
  await page.goto(`/@ada@${HOST}/100`)
  await hydrated(page)

  const request = await asked
  expect(new URL(request.url()).pathname).toBe(`/public-api/status/${HOST}/100`)
  // A host in the address is what the read needs, so the page paints the post itself
  // rather than the form that asks which instance to read from.
  await expect(page.getByText('Hello from the fixture.')).toBeVisible()
})

test('a bare handle stays on this instance instead of falling home', async ({ page }) => {
  await stubApi(page)
  await stubPublicApi(page)
  await signedIn(page)
  await page.goto('/@ada')
  await hydrated(page)

  // A bare handle is a name here, and the signed-in reader resolves it through their own
  // instance: what must not happen is the home timeline arriving instead of a profile.
  // The heading, not text-then-first: the off-canvas shell also carries the name in a
  // hidden span, which `.first()` would match on a phone or tablet.
  await expect(page.getByRole('heading', { name: 'Ada', exact: true })).toBeVisible()
  await expect(page).toHaveURL(/\/@ada$/)
})

test('a remote session opens its own post through the session, not the public proxy', async ({
  page,
}) => {
  await stubApi(page, { statuses: [status()] })
  await stubPublicApi(page)
  await signedIn(page, { host: REMOTE })

  const asked = []
  page.on('request', (request) => asked.push(new URL(request.url())))
  await page.goto('/home')
  await hydrated(page)

  // A bare handle resolves at the session's instance, which is also where the post's data
  // comes from, so the session's own author is written bare.
  const card = page.locator('li.card').filter({ hasText: 'Hello from the fixture.' })
  await expect(card.locator('header a').first()).toHaveAttribute('href', '/@ada')
  await expect(card.locator('header a').last()).toHaveAttribute('href', '/@ada/100')

  // Opening it reads the post through the session: the public proxy would hide private and
  // followers-only posts and answer without the reader's own verbs. The image proxy is
  // not a data read — a remote avatar is still fetched same-origin from `/public-api/image`.
  await card.locator('header a').last().click()
  await expect
    .poll(() => asked.some((url) => url.pathname === '/api/v1/statuses/100'))
    .toBe(true)
  expect(
    asked.filter((url) => url.pathname.startsWith('/public-api/') && url.pathname !== '/public-api/image'),
  ).toEqual([])
})

test('a remote session keeps the deployment host on host accounts', async ({ page }) => {
  const hostAuthor = { ...account, id: '9', acct: `ada@${HOST}` }
  await stubApi(page, {
    statuses: [
      status({
        id: '101',
        content: '<p>Posted on the deployment host.</p>',
        account: hostAuthor,
      }),
    ],
  })
  await stubPublicApi(page)
  await signedIn(page, { host: REMOTE })
  await page.goto('/home')
  await hydrated(page)

  // A bare `/@ada` here would name the session's own account, so an account of the
  // deployment host keeps the instance it belongs to.
  const card = page.locator('li.card').filter({ hasText: 'Posted on the deployment host.' })
  await expect(card.locator('header a').first()).toHaveAttribute('href', `/@ada@${HOST}`)
  await expect(card.locator('header a').last()).toHaveAttribute(
    'href',
    `/@ada@${HOST}/101`,
  )
})
