//! Content: what a post shows, including what it deliberately hides.

import { expect, test } from '@playwright/test'

import { HOST, account, signedIn, status, stubApi, stubPublicApi, stubStatusActions, hydrated } from '../fixtures.mjs'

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

test('a status preview card draws its title description and external link and is absent when null', async ({
  page,
}) => {
  const withCard = status({
    card: {
      url: 'https://example.test/article',
      title: 'A page',
      description: 'Page description',
      type: 'link',
      provider_name: 'Example',
      provider_url: 'https://example.test',
      image: 'https://files.example/card.png',
      image_description: 'Card image',
      kind: 'link',
    },
  })
  await stubApi(page, { statuses: [withCard] })
  await signedIn(page)
  await page.goto('/home')
  await hydrated(page)

  const card = page.locator('[data-preview-card][data-card-kind="link"]')
  await expect(card).toContainText('A page')
  await expect(card).toContainText('Page description')
  await expect(card).toContainText('Example')
  await expect(card.locator('a')).toHaveAttribute('href', 'https://example.test/article')
  await expect(card.locator('a')).toHaveAttribute('target', '_blank')
  await expect(card.locator('a')).toHaveAttribute('rel', /noopener/)
  await expect(card.locator('img[alt="Card image"]')).toBeVisible()
})

test('a status with a null card draws no preview card', async ({ page }) => {
  await stubApi(page, { statuses: [status({ card: null })] })
  await signedIn(page)
  await page.goto('/home')
  await hydrated(page)

  await expect(page.locator('[data-preview-card]')).toHaveCount(0)
})

test('forwarded reactions draw read-only chips with canonical and unknown shortcodes', async ({
  page,
}) => {
  const withReactions = status({
    account: {
      ...account,
      emojis: [
        {
          shortcode: 'blob',
          url: 'https://cdn.test/blob.png',
          static_url: null,
        },
      ],
    },
    reactions: [
      { reaction: '👍', count: 2 },
      { reaction: ':blob:', count: 1 },
      { reaction: ':missing:', count: 3 },
    ],
  })
  await stubApi(page, { statuses: [withReactions] })
  await signedIn(page)
  await page.goto('/home')
  await hydrated(page)

  const chips = page.locator('[data-reactions="forwarded"]')
  await expect(chips).toHaveCount(1)
  await expect(chips.locator('[aria-label="👍 reaction, 2"]')).toContainText('2')
  await expect(chips.locator('[aria-label=":blob: reaction, 1"]')).toContainText('1')
  await expect(chips.locator('[aria-label=":missing: reaction, 3"]')).toContainText(':missing:')
  await expect(chips.locator('img[alt=":blob:"]')).toHaveAttribute(
    'src',
    /\/public-api\/image\?url=https%3A%2F%2Fcdn\.test%2Fblob\.png/,
  )
  // Nodus forwards tallies as display data: the chips choose no reaction.
  await expect(chips.locator('button')).toHaveCount(0)
})
