//! Content: what a post shows, including what it deliberately hides.

import { expect, test } from '@playwright/test'

import { HOST, signedIn, status, stubApi, stubPublicApi, stubStatusActions, hydrated } from '../fixtures.mjs'

test('the timeline renders the post the API returned', async ({ page }) => {
  await stubApi(page, { statuses: [status({ content: '<p>First fixture post.</p>' })] })
  await signedIn(page)
  await page.goto('/')
  await hydrated(page)

  await expect(page.getByText('First fixture post.')).toBeVisible()
})

test('a sensitive post hides its media behind a label until asked', async ({ page }) => {
  const media = {
    id: 'm1',
    type: 'image',
    url: 'https://files.example/one.png',
    preview_url: 'https://files.example/one.png',
    description: 'a picture',
    meta_width: 800,
    meta_height: 600,
  }
  await stubApi(page, {
    statuses: [
      status({
        content: '<p>Behind a warning.</p>',
        sensitive: true,
        media_attachments: [media],
      }),
    ],
  })
  await signedIn(page)
  await page.goto('/')
  await hydrated(page)

  // The picture is present but blurred: the point of the gate is that the reader can
  // see that *something* is there, not that the bytes were withheld.
  const picture = page.locator('img[src*="one.png"]')
  await expect(picture).toHaveCSS('filter', /blur/)
  await expect(page.getByRole('button', { name: /sensitive content/i })).toBeVisible()

  await page.getByRole('button', { name: /sensitive content/i }).first().click()
  await expect(picture).not.toHaveCSS('filter', /blur/)
})

test('a signed-in post toggles favourites and bookmarks through the POST verb routes', async ({
  page,
}) => {
  const initial = status({ favourites_count: 1, favourited: false, bookmarked: false })
  await stubApi(page, { statuses: [initial] })
  const actions = await stubStatusActions(page, initial)
  await signedIn(page)
  await page.goto('/home')
  await hydrated(page)

  // Favourite: the answer's count and flag are what the card paints, not a guess.
  const addFavourite = page.getByRole('button', { name: 'Add to favourites' })
  await expect(addFavourite).toBeVisible()
  await expect(addFavourite).not.toHaveClass(/btn-active/)
  await addFavourite.click()
  const removeFavourite = page.getByRole('button', { name: 'Remove from favourites' })
  await expect(removeFavourite).toHaveClass(/btn-active/)
  await expect(removeFavourite).toContainText('2')
  expect(actions.sent.at(-1)).toMatchObject({ method: 'POST', verb: 'favourite' })

  await removeFavourite.click()
  await expect(addFavourite).toBeVisible()
  await expect(addFavourite).not.toHaveClass(/btn-active/)
  await expect(addFavourite).toContainText('1')
  expect(actions.sent.at(-1)).toMatchObject({ method: 'POST', verb: 'unfavourite' })

  // Bookmark: the icon-only verb carries its state in the accessible name and highlight.
  await page.getByRole('button', { name: 'Save for later' }).click()
  const removeBookmark = page.getByRole('button', { name: 'Remove from bookmarks' })
  await expect(removeBookmark).toHaveClass(/btn-active/)
  expect(actions.sent.at(-1)).toMatchObject({ method: 'POST', verb: 'bookmark' })

  await removeBookmark.click()
  await expect(page.getByRole('button', { name: 'Save for later' })).not.toHaveClass(
    /btn-active/,
  )
  expect(actions.sent.at(-1)).toMatchObject({ method: 'POST', verb: 'unbookmark' })
  expect(actions.sent.map((call) => call.method)).toEqual(['POST', 'POST', 'POST', 'POST'])
})

test('a post link opened without a session names its instance', async ({ page }) => {
  await stubApi(page)
  await stubPublicApi(page)
  await page.goto('/status/100')
  await hydrated(page)

  await expect(page.getByText('Read this post')).toBeVisible()
  // The shell stays, because the rail is how a visitor signs in; the page itself offers no
  // action that needs a token, which is what a shared link must not require.
  await expect(page.getByRole('button', { name: /favourite|boost|reply/i })).toHaveCount(0)
  await expect(
    page.locator(
      'button[title="Add to favourites"], button[title="Save for later"], button[title="Boost to your followers"], button[title="Reply to this post"]',
    ),
  ).toHaveCount(0)
})

test('a hosted post link renders the post for an anonymous reader', async ({ page }) => {
  await stubApi(page, { statuses: [status({ content: '<p>Public and readable.</p>' })] })
  await stubPublicApi(page, { status: status({ content: '<p>Public and readable.</p>' }) })
  // The read goes through this app's own proxy, not straight to the instance: a visitor's
  // browser never talks to the host in the link.
  const read = page.waitForRequest((request) => request.url().includes('/public-api/status/'))
  await page.goto(`/status/${HOST}/100`)
  await hydrated(page)

  await expect(page.getByText('Public and readable.')).toBeVisible()
  expect((await read).url()).toContain(`/public-api/status/${HOST}/100`)
  await expect(page.getByRole('button', { name: /favourite|boost|reply/i })).toHaveCount(0)
  await expect(
    page.locator(
      'button[title="Add to favourites"], button[title="Save for later"], button[title="Boost to your followers"]',
    ),
  ).toHaveCount(0)
})
