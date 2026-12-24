//! The library shelf and the reader: spreads, the strip, resume and the placeholder.
//!
//! One fixture, two formats. `pages-rtl` gets statuses carrying 1, 2, 3 and 4 attachments
//! and a deleted status; `strip` gets the same posts flattened into one run. The tests open
//! both by their address, turn pages the way the reader does, and assert the things the
//! contract numbers: a right-bound spread, no gap in the strip, a saved page restored after
//! a reload, and a deleted status still taking its place on the page.

import { expect, test } from '@playwright/test'

import { ACCOUNT_ID, CORS, hydrated, signedIn, stubApi } from '../fixtures.mjs'

/** One attachment as the instance sends it: a size, a still, and the uploader's words. */
function attachment(id, { width = 800, height = 600, description = `Picture ${id}` } = {}) {
  return {
    id: String(id),
    type: 'image',
    url: `https://files.example/${id}.png`,
    preview_url: null,
    remote_url: null,
    description,
    blurhash: null,
    width,
    height,
    meta: { original: { width, height, aspect: width / height } },
  }
}

/** A status with the given attachments, as the library's item payload carries it. */
function post(id, attachments) {
  return {
    id,
    created_at: '2026-11-07T12:00:00.000Z',
    content: `<p>Post ${id}</p>`,
    visibility: 'public',
    account: { id: ACCOUNT_ID, acct: 'ada', display_name: 'Ada' },
    media_attachments: attachments,
    mentions: [],
    tags: [],
  }
}

/** The item list of the page fixture: 1, 2, 3 and 4 attachments, then a deleted post. */
function pageItems() {
  return [
    { position: 0, status: post('11', [attachment(11, { width: 600, height: 900, description: '' })]) },
    {
      position: 1,
      status: post('12', [
        attachment(12, { width: 800, height: 600, description: 'A green door' }),
        attachment(13, { width: 800, height: 600, description: 'A blue boat' }),
      ]),
    },
    {
      position: 2,
      status: post('14', [
        attachment(14, { width: 800, height: 600 }),
        attachment(15, { width: 800, height: 600 }),
        attachment(16, { width: 800, height: 600 }),
      ]),
    },
    {
      position: 3,
      status: post('17', [
        attachment(17, { width: 800, height: 600 }),
        attachment(18, { width: 800, height: 600 }),
        attachment(19, { width: 800, height: 600 }),
        attachment(20, { width: 800, height: 600 }),
      ]),
    },
    {
      position: 4,
      status: null,
      status_uri: 'https://stub.instance/users/ada/statuses/21',
      reason: 'deleted',
    },
  ].map((item) => ({ status_uri: null, reason: null, ...item }))
}

/** The strip fixture: three posts, no gaps between them. */
function stripItems() {
  return [
    { position: 0, status: post('31', [attachment(31, { width: 800, height: 1200 })]) },
    { position: 1, status: post('32', [attachment(32, { width: 800, height: 900 })]) },
    { position: 2, status: post('33', [attachment(33, { width: 800, height: 1000 })]) },
  ].map((item) => ({ status_uri: null, reason: null, ...item }))
}

/** The paginated strip fixture: 42 posts, delivered as a full first page and two more. */
function longStripItems() {
  return Array.from({ length: 42 }, (_, at) => {
    const id = String(900 + at)
    return {
      position: at,
      status: post(id, [attachment(id, { width: 800, height: 1200 })]),
      status_uri: null,
      reason: null,
    }
  })
}

/** One library as both the shelf list and the reader's page name it. */
function library(id, name, format, itemCount) {
  return {
    id,
    account_id: ACCOUNT_ID,
    slug: name.toLowerCase(),
    name,
    summary: `${name} fixture`,
    visibility: 'private',
    format,
    cover: {
      id: `${id}-cover`,
      url: 'https://files.example/cover.png',
      preview_url: null,
      width: 1200,
      height: 1600,
      description: `${name} cover`,
    },
    item_count: itemCount,
    created_at: '2026-11-07T12:00:00.000Z',
    updated_at: '2026-11-07T12:00:00.000Z',
  }
}

/**
 * Answer the library routes and record what the reader writes.
 *
 * Registered after `stubApi`, whose catch-all answers `/api/**` with `[]`: a shelf read that
 * fell through to it would be an empty shelf, which is the bug these tests would miss.
 */
async function stubLibraries(page) {
  const long = longStripItems()
  const books = {
    7: { library: library('7', 'Spreads', 'pages-rtl', 5), items: pageItems() },
    8: { library: library('8', 'Strip', 'strip', 3), items: stripItems() },
    9: {
      library: library('9', 'Long strip', 'strip', long.length),
      items: long.slice(0, 40),
      next: long.slice(40),
      next_after_position: 39,
    },
  }
  const writes = []
  let saved = null

  await page.route('**/api/v1/libraries**', async (route) => {
    const request = route.request()
    const url = new URL(request.url())
    const parts = url.pathname.split('/').filter(Boolean)
    // /api/v1/libraries → the shelf
    const last = parts.at(-1)
    if (last === 'libraries') {
      return route.fulfill({ headers: CORS, json: Object.values(books).map((book) => book.library) })
    }
    const book = books[last]
    if (book) {
      return route.fulfill({
        headers: CORS,
        json: {
          library: book.library,
          items: book.items,
          next_after_position: book.next_after_position ?? null,
        },
      })
    }
    const id = parts.at(-2)
    if (last === 'items') {
      const target = books[id]
      if (!target?.next) {
        return route.fulfill({ headers: CORS, json: [] })
      }
      const after = Number(url.searchParams.get('after_position') ?? '0')
      return route.fulfill({
        headers: CORS,
        json: target.next.filter((item) => item.position > after),
      })
    }
    if (last === 'progress') {
      if (request.method() === 'PUT') {
        const body = request.postDataJSON()
        writes.push(body)
        saved = { ...body, updated_at: '2026-11-07T12:00:00.000Z' }
        return route.fulfill({ status: 204, headers: CORS })
      }
      return route.fulfill({ headers: CORS, json: { progress: books[id] ? saved : null } })
    }
    return route.fulfill({ status: 404, headers: CORS, json: { error: 'library does not exist' } })
  })

  return { writes }
}

/** The shelf, with both books stubbed. */
async function shelf(page) {
  // `stubApi` first: Playwright consults handlers newest-first, so the library routes
  // registered after it win over its `/api/**` catch-all (which would answer the shelf
  // with an empty list).
  await stubApi(page)
  const stub = await stubLibraries(page)
  await signedIn(page)
  await page.goto('/libraries')
  await hydrated(page)
  return stub
}

/** One book open at its cover. */
async function open(page, id) {
  await stubApi(page)
  const stub = await stubLibraries(page)
  await signedIn(page)
  await page.goto(`/libraries/${id}`)
  await hydrated(page)
  return stub
}

test('the shelf lists both books and the first spread is bound right to left', async ({ page }) => {
  await shelf(page)

  await expect(page.getByRole('heading', { name: 'Libraries' })).toBeVisible()
  await expect(page.getByRole('button', { name: /Spreads/ })).toBeVisible()
  await expect(page.getByRole('button', { name: /Strip/ })).toBeVisible()
  await page.getByRole('button', { name: /Spreads/ }).click()

  // The cover stands alone: it carries no page number and no spread.
  await expect(page.getByRole('button', { name: 'Open' })).toBeVisible()
  await expect(page.locator('[data-page]')).toHaveCount(0)

  await page.getByRole('button', { name: 'Open' }).click()

  // The first status carries one picture, so page 1 is alone — and alone where page 0 of a
  // spread sits in a right-bound book: the right-hand half of the reader. Measure against
  // the reader's own box: the viewport's midpoint sits past it by the page padding and the
  // scrollbar gutter.
  const single = await page.locator('[data-page="1"]').boundingBox()
  const reader = await page.locator('section[aria-label="Spreads"]').boundingBox()
  expect(single).not.toBeNull()
  expect(reader).not.toBeNull()
  expect(single.x).toBeGreaterThanOrEqual(reader.x + reader.width / 2 - 1)

  // The second status carries two, so it is one spread: page 2 on the right, page 3 on the
  // left, and the reading order is right page then left page.
  await page.keyboard.press('ArrowLeft')
  const right = await page.locator('[data-page="2"]').boundingBox()
  const left = await page.locator('[data-page="3"]').boundingBox()
  expect(right).not.toBeNull()
  expect(left).not.toBeNull()
  expect(right.x).toBeGreaterThan(left.x)
})

test('ArrowLeft advances a spread at a time and a spread never crosses a status', async ({
  page,
}) => {
  await open(page, '7')
  await page.getByRole('button', { name: 'Open' }).click()

  // The second post carries two pictures, so it is one spread: its pages are 2 and 3.
  await page.keyboard.press('ArrowLeft')
  await expect(page.locator('[data-page="2"]')).toBeVisible()
  await expect(page.locator('[data-page="3"]')).toBeVisible()
  await expect(page.locator('[data-page="1"]')).toHaveCount(0)

  // The third post carries three: a spread (pages 4, 5) and then a single page (6). The
  // single page is alone in its spread rather than paired with the next status's first.
  await page.keyboard.press('ArrowLeft')
  await expect(page.locator('[data-page="4"]')).toBeVisible()
  await expect(page.locator('[data-page="5"]')).toBeVisible()
  await page.keyboard.press('ArrowLeft')
  await expect(page.locator('[data-page="6"]')).toBeVisible()
  await expect(page.locator('[data-page="7"]')).toHaveCount(0)

  // ArrowRight goes back a spread, and Escape leaves for the shelf.
  await page.keyboard.press('ArrowRight')
  await expect(page.locator('[data-page="4"]')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('heading', { name: 'Libraries' })).toBeVisible()
})

test('End reaches the deleted status, which keeps its page and says so', async ({ page }) => {
  await open(page, '7')
  await page.getByRole('button', { name: 'Open' }).click()
  await page.keyboard.press('End')

  // Four posts of pictures then the deleted one: its placeholder is the last page, and the
  // book counts it rather than ending early.
  await expect(page.getByText('this page was deleted.')).toBeVisible()
  await expect(page.getByText('Spreads').first()).toBeVisible()

  // A picture without a description is announced by its page, and says so where the author
  // can fix it.
  await page.keyboard.press('Home')
  await page.getByRole('button', { name: 'Open' }).click()
  await expect(page.getByText('No alt text').first()).toBeVisible()
  await expect(page.getByRole('img', { name: /page 1, no description/ })).toBeVisible()
})

test('the strip is one scroll container with no gap between the posts', async ({ page }) => {
  await open(page, '8')

  const sections = page.locator('[data-status]')
  await expect(sections).toHaveCount(3)

  const first = await sections.nth(0).boundingBox()
  const second = await sections.nth(1).boundingBox()
  expect(first).not.toBeNull()
  expect(second).not.toBeNull()
  // Zero vertical gap: the second post starts exactly where the first ends.
  expect(Math.round(second.y - (first.y + first.height))).toBe(0)

  // One scrolling element, not one per page.
  await expect(page.locator('.overflow-y-auto')).toHaveCount(1)
})

test('the saved page is restored after a reload', async ({ page }) => {
  const stub = await open(page, '7')
  await page.getByRole('button', { name: 'Open' }).click()
  await page.keyboard.press('ArrowLeft')

  // The write happens 500 ms after the page settles.
  const write = page.waitForRequest(
    (request) => request.method() === 'PUT' && request.url().includes('/progress'),
    { timeout: 5000 },
  )
  await write
  await expect.poll(() => stub.writes.length).toBeGreaterThan(0)
  expect(stub.writes.at(-1)).toMatchObject({ status_id: '12', page_index: 0 })

  await page.reload()
  await hydrated(page)

  // The saved status is the second post, so the reader lands on its spread — not the cover.
  await expect(page.locator('[data-page="2"]')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Open' })).toHaveCount(0)
})

test('leaving the reader before the settle timer fires does not crash', async ({ page }) => {
  const crashes = []
  page.on('pageerror', (error) => crashes.push(String(error)))
  page.on('console', (message) => {
    if (message.type() === 'error' && /panicked|RuntimeError|unreachable/i.test(message.text())) {
      crashes.push(message.text())
    }
  })

  await open(page, '7')
  await page.getByRole('button', { name: 'Open' }).click()
  await expect(page.locator('[data-page="1"]')).toBeVisible()

  // Turning a page schedules a 500 ms progress write; leaving immediately disposes the
  // signals that write would touch. The forgotten timer used to panic when it fired.
  await page.keyboard.press('ArrowLeft')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('heading', { name: 'Libraries' })).toBeVisible()

  await page.waitForTimeout(700)
  expect(crashes, crashes.join('\n')).toEqual([])
})

test('appending the next strip page keeps the scrolled position', async ({ page }) => {
  await open(page, '9')

  const container = page.locator('.overflow-y-auto')
  const sections = container.locator('[data-status]')
  await expect(sections).toHaveCount(40)

  // Scrolling to the end asks for the second page. The offset is the reader's place, so
  // the append must not rebuild the scroll container and snap it back to zero.
  const before = await container.evaluate((element) => {
    element.scrollTop = element.scrollHeight - element.clientHeight
    return element.scrollTop
  })
  expect(before).toBeGreaterThan(0)

  await expect(sections).toHaveCount(42)
  const after = await container.evaluate((element) => element.scrollTop)
  expect(after).toBeGreaterThanOrEqual(before - 1)
})
