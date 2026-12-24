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

test('account and status preview cards link through handle paths and prefix remote handles', async ({
  page,
}) => {
  const author = {
    ...account,
    id: '3',
    acct: 'carol@remote.example',
    display_name: 'Carol',
    emojis: [],
  }
  const accountCard = status({
    id: '101',
    card: {
      url: '',
      title: '',
      description: 'Account card description',
      type: 'account',
      provider_name: '',
      provider_url: '',
      image: null,
      image_description: null,
      kind: 'account',
      account: author,
    },
  })
  const statusCard = status({
    id: '102',
    card: {
      url: '',
      title: '',
      description: '',
      type: 'status',
      provider_name: '',
      provider_url: '',
      image: null,
      image_description: null,
      kind: 'status',
      status: {
        id: '400',
        uri: 'https://remote.example/notes/400',
        url: 'https://remote.example/notes/400',
        created_at: '2026-11-10T00:00:00Z',
        content: '<p>the target body</p>',
        content_text: 'the target body :wave:',
        spoiler_text: '',
        sensitive: false,
        visibility: 'public',
        account: {
          ...account,
          id: '4',
          acct: 'bob@remote.example',
          display_name: 'Bob',
          emojis: [
            {
              shortcode: 'wave',
              url: 'https://cdn.test/wave.png',
              static_url: null,
            },
          ],
        },
      },
    },
  })
  await stubApi(page, { statuses: [accountCard, statusCard] })
  await signedIn(page)
  await page.goto('/home')
  await hydrated(page)

  const accountPreview = page.locator('[data-preview-card][data-card-kind="account"]')
  await expect(accountPreview).toContainText('Account card description')
  await expect(accountPreview.locator('a')).toHaveAttribute('href', '/@carol@remote.example')
  await expect(accountPreview.locator('a')).toContainText('@carol@remote.example')
  await expect(accountPreview.locator('a')).not.toHaveAttribute('target', '_blank')

  const statusPreview = page.locator('[data-preview-card][data-card-kind="status"]')
  await expect(statusPreview.locator('a')).toHaveAttribute('href', '/@bob@remote.example/400')
  await expect(statusPreview).toContainText('@bob@remote.example')
  await expect(statusPreview).toContainText('2026-11-10')
  await expect(statusPreview).toContainText('the target body')
  await expect(statusPreview.locator('img[alt=":wave:"]')).toHaveAttribute(
    'src',
    'https://cdn.test/wave.png',
  )
})

test('a long forwarded reaction key wraps inside its chip instead of widening the page', async ({
  page,
}) => {
  const longKey = `:${'emojiname'.repeat(8)}:`
  const withReactions = status({
    reactions: [
      { reaction: longKey, count: 9999 },
      { reaction: '👍', count: 2 },
    ],
  })
  await stubApi(page, { statuses: [withReactions] })
  await signedIn(page)
  await page.goto('/home')
  await hydrated(page)

  const longChip = page.locator('[data-reactions="forwarded"] [data-reaction-chip]').filter({
    hasText: '9999',
  })
  await expect(longChip).toHaveAttribute('aria-label', `${longKey} reaction, 9999`)
  await expect(longChip).toContainText(longKey)
  const metrics = await page.evaluate(() => ({
    width: window.innerWidth,
    body: document.body.scrollWidth,
    rects: [...document.querySelectorAll('[data-reactions="forwarded"] [data-reaction-chip]')].map(
      (element) => {
        const rect = element.getBoundingClientRect()
        return { left: rect.left, right: rect.right }
      },
    ),
  }))
  expect(metrics.rects).toHaveLength(2)
  expect(metrics.body).toBeLessThanOrEqual(metrics.width + 1)
  for (const rect of metrics.rects) {
    expect(rect.left).toBeGreaterThanOrEqual(-1)
    expect(rect.right).toBeLessThanOrEqual(metrics.width + 1)
  }
})

test('a public post paints its preview card and forwarded reactions with no action verbs', async ({
  page,
}) => {
  const single = status({
    card: {
      url: 'https://example.test/article',
      title: 'Public page',
      description: 'Public description',
      type: 'link',
      provider_name: 'Example',
      provider_url: 'https://example.test',
      image: null,
      image_description: null,
      kind: 'link',
    },
    reactions: [{ reaction: '👍', count: 2 }],
  })
  await stubApi(page)
  await stubPublicApi(page, { status: single })
  const read = page.waitForRequest((request) => request.url().includes('/public-api/status/'))
  await page.goto(`/status/${HOST}/100`)
  await hydrated(page)

  await expect(page.locator('[data-preview-card][data-card-kind="link"]')).toContainText(
    'Public page',
  )
  await expect(
    page.locator('[data-reactions="forwarded"] [aria-label="👍 reaction, 2"]'),
  ).toContainText('2')
  await expect(page.locator('[data-preview-card] button')).toHaveCount(0)
  await expect(page.getByRole('button', { name: /favourite|boost|reply/i })).toHaveCount(0)
  expect((await read).url()).toContain('/public-api/status/')
})
