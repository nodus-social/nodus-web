//! Addresses: a handle opens the profile it names, and a shared post keeps its instance.
//!
//! The profile links this site writes are handle addresses (`/@name@host`), and a shared
//! thread link names its host (`/status/{host}/{id}`); the canonical
//! `/accounts/{host}/{name}` form and pasted `/@name@host/{id}` links have to land too.

import { expect, test } from '@playwright/test'

import { HOST, hydrated, signedIn, status, stubApi, stubPublicApi } from '../fixtures.mjs'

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
  // `/status/100` would point at this origin or lose which instance holds the post.
  const card = page.locator('li.card').filter({ hasText: 'Hello from the fixture.' })
  await expect(card.locator('header a').first()).toHaveAttribute('href', `/@ada@${HOST}`)
  await expect(card.locator('header a').last()).toHaveAttribute(
    'href',
    `/status/${HOST}/100`,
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
