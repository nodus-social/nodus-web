//! The banners an account published, as another reader sees them.
//!
//! The published document is a narrow copy of the owner's three banner regions, read from
//! `GET /api/v1/accounts/:id/style_public`. The `top` region is drawn in normal flow above
//! the profile card; `left` and `right` are drawn in the page's outer gutter tracks, one per
//! column, and only from the `xl` breakpoint up, because below that there is no gutter and a
//! side banner must not turn into a strip under the top one. The stubs below answer that one
//! address; `stubApi`'s catch-all answers everything else, and the profile treats a 404 as
//! "nothing published", not as a failure to report.

import { expect, test } from '@playwright/test'

import {
  CORS,
  FEATURES,
  HOST,
  account,
  hydrated,
  otherAccount,
  signedIn,
  stubApi,
  stubPublicApi,
} from '../fixtures.mjs'

const STYLE_PUBLIC = `**/api/v1/accounts/${account.id}/style_public`

// The gutter suites pin their own widths: 1440 is above the frame's `xl` breakpoint
// (60rem, 960 px), where a gutter track exists, and 900 is below it, where none does.

/** One picture slot in the wire shape `nodus-backend` publishes. */
function slot(url, alt, sensitive = false) {
  return { url, alt, sensitive }
}

/** The narrow document: only the three banners, never the owner's navigation or rail. */
function published(overrides = {}) {
  return {
    top: {
      split: 'horizontal',
      slots: [slot('https://files.example/top.png', 'Top banner')],
    },
    left: {
      split: 'vertical',
      slots: [slot('https://files.example/left.png', 'Left banner')],
    },
    right: {
      split: 'vertical',
      slots: [slot('https://files.example/right.png', 'Right banner')],
    },
    ...overrides,
  }
}

async function profileWithBanners(page, answer, { path = `/accounts/${account.id}`, search = false } = {}) {
  await stubApi(page, { notifications: [] })
  if (search) {
    await page.route('**/api/v2/search**', (route) =>
      route.fulfill({
        headers: CORS,
        json: { accounts: [account], statuses: [], hashtags: [] },
      }),
    )
  }
  await page.route(STYLE_PUBLIC, (route) => {
    if (answer.status) {
      return route.fulfill({ status: answer.status, headers: CORS, json: answer.json })
    }
    return route.fulfill({ headers: CORS, json: answer.json })
  })
  await signedIn(page)
  await page.goto(path)
  await hydrated(page)
}

test.describe('where the gutters are', () => {
  test.use({ viewport: { width: 1440, height: 900 } })

  test('the top banner sits above the card and the sides sit beside it', async ({ page }) => {
    await profileWithBanners(page, { json: published() })

    const top = page.locator('[data-profile-banner="top"]')
    const left = page.locator('[data-profile-banner="left"]')
    const right = page.locator('[data-profile-banner="right"]')
    await expect(top.locator('img')).toHaveAttribute('src', 'https://files.example/top.png')
    await expect(left.locator('img')).toHaveAttribute('src', 'https://files.example/left.png')
    await expect(right.locator('img')).toHaveAttribute('src', 'https://files.example/right.png')

    const card = await page.locator('header.card').boundingBox()
    const topBox = await top.boundingBox()
    const leftBox = await left.boundingBox()
    const rightBox = await right.boundingBox()

    // The top banner is above the card, not beside it.
    expect(topBox.y).toBeLessThan(card.y)
    expect(topBox.x).toBeGreaterThanOrEqual(card.x)

    // The side banners are in the gutters: one wholly left of the content column, one
    // wholly right of it. This is the assertion the old stacked layout fails: it put both
    // of them inside the column, under the top banner.
    expect(leftBox.x + leftBox.width).toBeLessThanOrEqual(card.x)
    expect(rightBox.x).toBeGreaterThanOrEqual(card.x + card.width)

    // Every one of them scrolls away with the page: never fixed, never sticky.
    for (const region of [top, left, right]) {
      const position = await region.evaluate((element) => getComputedStyle(element).position)
      expect(position).toBe('static')
    }
  })

  test('an account’s banners never stand in while another’s read is out', async ({ page }) => {
    // The frame's gutters belong to the root, which survives a navigation: if it kept the
    // previous account's answer, Grace's profile would show Ada's side pictures for as long
    // as her own read takes — long enough to read as "this is Grace's banner".
    const GRACE_STYLE = `**/api/v1/accounts/${otherAccount.id}/style_public`
    const grace = published({
      top: { split: 'horizontal', slots: [slot('https://files.example/grace-top.png', 'Top')] },
      left: {
        split: 'vertical',
        slots: [slot('https://files.example/grace-left.png', 'Left')],
      },
      right: {
        split: 'vertical',
        slots: [slot('https://files.example/grace-right.png', 'Right')],
      },
    })
    await profileWithBanners(page, { json: published() })
    await page.route(GRACE_STYLE, async (route) => {
      // A read that is still out when the assertion below runs.
      await new Promise((resolve) => setTimeout(resolve, 1200))
      return route.fulfill({ headers: CORS, json: grace })
    })
    await page.route(`**/api/v1/accounts/${otherAccount.id}`, (route) =>
      route.fulfill({ headers: CORS, json: otherAccount }),
    )
    const left = page.locator('[data-profile-banner="left"]')
    await expect(left.locator('img')).toHaveAttribute('src', 'https://files.example/left.png')

    // The client router, as a link inside the app would drive it.
    await page.evaluate((id) => {
      history.pushState({}, '', `/accounts/${id}`)
      dispatchEvent(new PopStateEvent('popstate'))
    }, otherAccount.id)

    // While Grace's read is in flight her gutters are empty, not Ada's.
    await expect(page.locator('[data-profile-banner]')).toHaveCount(0, { timeout: 800 })
    await expect(left.locator('img')).toHaveAttribute(
      'src',
      'https://files.example/grace-left.png',
      { timeout: 6000 },
    )
    await expect(page.locator('[data-profile-banner="right"] img')).toHaveAttribute(
      'src',
      'https://files.example/grace-right.png',
    )
  })

  test('a canonical profile address resolves the id before reading the style', async ({ page }) => {
    // `/accounts/{host}/{name}` is the permanent address the site links; the API addresses
    // an account by the id its instance minted. Passing the address straight to
    // `/api/v1/accounts/{host}%2F{name}/style_public` answers 404, so the frame's gutter read
    // must use the resolved id the profile screen's lookup already put in the store.
    const reads = []
    page.on('request', (request) => {
      if (new URL(request.url()).pathname.endsWith('/style_public')) {
        reads.push(new URL(request.url()).pathname)
      }
    })
    await profileWithBanners(page, { json: published() }, {
      path: `/accounts/${HOST}/${account.acct}`,
      search: true,
    })

    await expect(page.locator('[data-profile-banner="left"] img')).toHaveAttribute(
      'src',
      'https://files.example/left.png',
    )
    await expect(page.locator('[data-profile-banner="right"] img')).toHaveAttribute(
      'src',
      'https://files.example/right.png',
    )
    expect(reads).toEqual([`/api/v1/accounts/${account.id}/style_public`])
  })

  test('a signed-out canonical address never asks for a published style', async ({ page }) => {
    // A visitor holds no session, so the store on screen knows no id for `{host}/{name}` and
    // there is nothing to read. The address is the one the site links, so the id-less request
    // it would fall back to is `/api/v1/accounts/{host}%2F{name}/style_public`: a 404 per
    // profile, on an instance that does advertise `style_public`.
    const reads = []
    page.on('request', (request) => {
      if (new URL(request.url()).pathname.endsWith('/style_public')) {
        reads.push(new URL(request.url()).pathname)
      }
    })
    await stubApi(page, { notifications: [] })
    await stubPublicApi(page)
    await page.goto(`/accounts/${HOST}/${account.acct}`)
    await hydrated(page)
    // The visitor's profile, read through this app's own proxy.
    await expect(page.getByText('Ada').first()).toBeVisible()
    // Long enough for a read issued at mount to have been sent.
    await page.waitForTimeout(600)
    expect(reads, 'a signed-out frame has no id to read the style of').toEqual([])
    await expect(page.locator('[data-profile-banner]')).toHaveCount(0)
  })

  test('a sensitive published banner starts covered and reveals on request', async ({ page }) => {
    await profileWithBanners(page, {
      json: published({
        left: {
          split: 'vertical',
          slots: [slot('https://files.example/left.png', 'Left banner', true)],
        },
      }),
    })

    const covered = page.locator('[data-profile-banner="left"] [data-style-sensitive]')
    await expect(covered).toBeVisible()
    await expect(covered.locator('img')).toHaveClass(/blur-2xl/)
    const reveal = covered.locator('[data-style-sensitive-reveal]')
    await expect(reveal).toBeVisible()
    await expect(reveal).toHaveText('Sensitive picture — show')

    await reveal.click()
    await expect(reveal).toBeHidden()
    await expect(covered.locator('img')).not.toHaveClass(/blur-2xl/)
    await expect(covered.locator('img')).toBeVisible()

    // The reveal is this view's alone: nothing about it is written back to the instance.
    await page.reload()
    await hydrated(page)
    await expect(
      page.locator('[data-profile-banner="left"] [data-style-sensitive-reveal]'),
    ).toBeVisible()
  })

  test('the profile reads the published style once per load', async ({ page }) => {
    // The frame asks so it can draw the gutters and the profile asks so it can draw the top
    // banner; both go through the app-lifetime reader, so the second caller joins the read
    // in flight instead of issuing its own copy.
    const reads = []
    page.on('request', (request) => {
      if (new URL(request.url()).pathname === `/api/v1/accounts/${account.id}/style_public`) {
        reads.push(request.url())
      }
    })
    await profileWithBanners(page, { json: published() })
    await expect(page.locator('[data-profile-banner="top"]')).toBeVisible()
    expect(reads, 'the published style is read once on the first load').toHaveLength(1)

    for (const load of [2, 3]) {
      await page.reload()
      await hydrated(page)
      await expect(page.locator('[data-profile-banner="top"]')).toBeVisible()
      expect(reads, `the published style is read once on load ${load}`).toHaveLength(load)
    }
  })
})

test.describe('below the gutter breakpoint', () => {
  test.use({ viewport: { width: 900, height: 900 } })

  test('the side banners are not drawn and the page still stands', async ({ page }) => {
    await profileWithBanners(page, { json: published() })

    await expect(page.locator('[data-profile-banner="top"]')).toBeVisible()
    // The gutter column is part of the frame's grid in both layouts, so the region is in
    // the tree here — hidden by `hidden xl:flex`, which is the only way a server render can
    // promise the same nodes before it knows the viewport. What matters is that it is not
    // drawn and takes no space: no strip under the top banner, no reserved box.
    for (const side of ['left', 'right']) {
      const banner = page.locator(`[data-profile-banner="${side}"]`)
      await expect(banner).toBeHidden()
      expect(await banner.boundingBox(), `${side} gutter banner reserves no box`).toBeNull()
    }
    await expect(page.locator('header.card')).toBeVisible()
  })
})

test('an instance that does not serve published styles is never asked for them', async ({
  page,
}) => {
  // The static bundle has no island carrying the capability row, so its first frame does not
  // know yet whether the instance serves `style_public`. Asking anyway spends a request per
  // profile on every instance that does not, and the answer it would get is a 404.
  const reads = []
  page.on('request', (request) => {
    if (new URL(request.url()).pathname.endsWith('/style_public')) {
      reads.push(request.url())
    }
  })
  await stubApi(page, {
    notifications: [],
    features: FEATURES.filter((feature) => feature !== 'style_public'),
  })
  await signedIn(page)
  await page.goto(`/accounts/${account.id}`)
  await hydrated(page)
  await expect(page.locator('header.card')).toBeVisible()
  // Long enough for a read issued at mount to have been sent.
  await page.waitForTimeout(600)
  expect(reads, 'no read when the instance does not advertise style_public').toHaveLength(0)
  await expect(page.locator('[data-profile-banner]')).toHaveCount(0)
})

test('a never-published account draws no banners and no error', async ({ page }) => {
  await profileWithBanners(page, {
    status: 404,
    json: { error: 'This account has published no style' },
  })

  await expect(page.locator('[data-profile-banner]')).toHaveCount(0)
  await expect(page.getByRole('alert')).toHaveCount(0)
})
