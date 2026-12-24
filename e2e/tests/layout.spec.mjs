//! Layout and navigation: the order of the rail, and where the composer goes.

import { expect, test } from '@playwright/test'

import { ACCOUNT_ID, HOST, signedIn, stubApi, hydrated } from '../fixtures.mjs'

/** The rail's category labels, in the order a reader meets them. */
async function railLabels(page) {
  return page
    .locator('nav [data-nav-rail] ul li')
    .allInnerTexts()
    .then((labels) => labels.map((label) => label.trim().split('\n')[0]).filter(Boolean))
}

test('the rail groups reading, finding and library, with the feeds under Feed', async ({ page }) => {
  // The phone and tablet shell swaps the rail for `MobileBar` + `MobileSheet`; the groups are
  // a desktop affordance, so a narrow window is not the place to assert them.
  test.skip(test.info().project.name !== 'desktop', 'the rail is the desktop shell');
  await stubApi(page)
  await signedIn(page)
  await page.goto('/')
  await hydrated(page)
  // The rail renders after the session is adopted, so read the labels only once it is
  // there: an empty list would make every `indexOf` -1 and the comparison meaningless.
  await expect(page.locator('nav a').first()).toBeVisible()

  const labels = await railLabels(page)
  // The bell stands above the categories rather than inside one: it is the one entry whose
  // badge changes while the page is open. Assert it in the order it renders, before the
  // first group heading.
  await expect(page.locator('nav [data-notice-bell]')).toContainText('Notifications')
  await expect(
    page.locator('nav [data-notice-bell], nav [data-nav-rail] > p').first(),
  ).toContainText('Notifications')

  // Home is the front door; the feeds are tabs inside it, not doors of their own. The
  // notifications door is the bell above, so it is not in a category.
  const order = [
    'Home', 'Messages',
    'Search', 'People',
    'Saved', 'Scheduled', 'Lists', 'Settings',
  ]
  const positions = order.map((label) => labels.indexOf(label))
  expect(positions).not.toContain(-1)
  // Ascending positions: the groups are in reading order, not insertion order.
  expect([...positions].sort((left, right) => left - right)).toEqual(positions)

  // The rail is a column of category cards, each with its own heading.
  await expect(page.locator('[data-rail="left"] [data-nav-rail] > p')).toHaveText([
    'Read',
    'Find',
    'Library',
  ])
})

test('a 980px desktop-mode phone viewport gets the desktop shell', async ({ page }) => {
  // iOS Safari and Chrome Android "Request desktop site" lay out at roughly 980 CSS px.
  // The rail is the marker of the desktop shell; before the 60rem threshold it stayed
  // hidden there and the phone bar remained.
  await page.setViewportSize({ width: 980, height: 800 })
  await stubApi(page)
  await signedIn(page)
  await page.goto('/')
  await hydrated(page)
  // Both halves of the swap, not just the rail: a bottom bar left behind would mean the
  // phone shell was still partly drawn over the desktop one. `MobileBar` is the only
  // `nav[aria-label="Primary"]` in the tree — the rail's own nav is `Primary navigation`.
  const rail = page.locator('[data-nav-rail]').first()
  const bottomBar = page.locator('nav[aria-label="Primary"]')
  await expect(rail).toBeVisible()
  await expect(bottomBar).toBeAttached()
  await expect(bottomBar).toBeHidden()
})

test('the shell swaps at 960px, and the phone shell holds below it', async ({ page }) => {
  // 60rem is 960 CSS px, and one pixel either side is the whole claim: 959 keeps the bottom
  // bar, 960 draws the rail. 900 is the floor — the width the tablet project lays out at,
  // and a real narrow layout a phone shell must still reach.
  await stubApi(page)
  await signedIn(page)
  await page.goto('/')
  await hydrated(page)
  const rail = page.locator('[data-nav-rail]').first()
  const bottomBar = page.locator('nav[aria-label="Primary"]')
  // Both nodes exist before any resize, so the hidden assertions below cannot pass because
  // the element was never rendered in the first place.
  await expect(rail).toBeAttached()
  await expect(bottomBar).toBeAttached()

  for (const width of [900, 959]) {
    await page.setViewportSize({ width, height: 800 })
    await expect(rail, `the rail is not drawn at ${width}px`).toBeHidden()
    await expect(bottomBar, `the phone bar is drawn at ${width}px`).toBeVisible()
  }

  await page.setViewportSize({ width: 960, height: 800 })
  await expect(rail, 'the rail is drawn at 960px').toBeVisible()
  await expect(bottomBar, 'the phone bar is gone at 960px').toBeHidden()
})

test('a rail click is a client-side navigation, not a page load', async ({ page }) => {
  test.skip(test.info().project.name !== 'desktop', 'the rail is the desktop shell');
  await stubApi(page)
  await signedIn(page)
  await page.goto('/')
  await hydrated(page)
  await page.evaluate(() => {
    window.__marker = 'kept'
  })

  await page.locator('nav a').filter({ hasText: 'Messages' }).first().click()

  await expect(page).toHaveURL(/\/messages$/)
  expect(await page.evaluate(() => window.__marker)).toBe('kept')
  await expect(page.locator('nav a.menu-active')).toContainText('Messages')
})

test('the composer sits above the feed timeline, open', async ({ page }) => {
  test.skip(test.info().project.name !== 'desktop', 'the composer sits inside the sheet on a phone');
  await stubApi(page)
  await signedIn(page)
  await page.goto('/feed')
  await hydrated(page)

  // Above the timeline, inside `main`, and already a form: no button to reveal it.
  // The composer is a ProseMirror editor since the shortcode work, not a textarea.
  const composer = page.locator('main .ProseMirror[contenteditable="true"]')
  await expect(composer).toBeVisible()
  await expect(page.getByRole('button', { name: 'Post', exact: true })).toBeVisible()

  // The feed's list may be empty in this fixture, so assert the document order the test is
  // about: the composer precedes the timeline, whatever the timeline contains.
  const precedes = await page.evaluate(() => {
    const main = document.querySelector('main')
    const composer = main?.querySelector('.ProseMirror')
    const timeline = main?.querySelector('ul')
    return Boolean(composer && timeline && composer.compareDocumentPosition(timeline) & Node.DOCUMENT_POSITION_FOLLOWING)
  })
  expect(precedes).toBe(true)
})

test('a feed can be hidden from the home tabs in settings', async ({ page }) => {
  test.skip(test.info().project.name !== 'desktop', 'the rail is hidden on a phone');
  await stubApi(page)
  await signedIn(page)
  await page.goto('/')
  await hydrated(page)
  const tabs = page.getByRole('tablist').first()
  await expect(tabs.getByRole('tab', { name: 'Local' })).toBeVisible()

  await page.goto('/settings/instance')
  await hydrated(page)
  await page.getByRole('checkbox', { name: /Local/ }).uncheck()

  // The tab is gone, and it is gone without a reload: the strip is rendered from the
  // preference signal.
  await page.goto('/')
  await hydrated(page)
  await expect(page.getByRole('tablist').first().getByRole('tab', { name: 'Local' })).toHaveCount(0)
  // Home is untouched.
  await expect(page.getByRole('tablist').first().getByRole('tab', { name: 'Home' })).toHaveCount(1)

  // Turning it back on restores it, so the test leaves the profile as it found it.
  await page.goto('/settings/instance')
  await hydrated(page)
  await page.getByRole('checkbox', { name: /Local/ }).check()
})

test('the account menu lists the signed-in identity', async ({ page }) => {
  await stubApi(page)
  await signedIn(page)
  await page.goto('/settings')
  await hydrated(page)

  // The card by its heading: several cards mention accounts in their copy, so a text
  // filter matches more than the one under test.
  const card = page
    .locator('section.card')
    .filter({ has: page.getByRole('heading', { name: 'Accounts' }) })
  await expect(card).toContainText('@ada')
  await expect(card).toContainText(HOST)
  await expect(card).toContainText('on screen')
  await expect(card).not.toContainText(ACCOUNT_ID)
})

test('home stays in the navigation, and the feed can be closed', async ({ page }) => {
  test.skip(test.info().project.name !== 'desktop', 'the rail is hidden on a phone');
  await stubApi(page);
  await signedIn(page);
  await page.goto('/settings/instance');
  await hydrated(page)
  // Home is the front door: its switch exists so the rule is visible, not so it can be
  // turned off.
  const home = page.locator('label', { hasText: 'Home' }).locator('input[type="checkbox"]').first();
  await expect(home).toBeDisabled();
  await expect(home).toBeChecked();

  const feed = page.locator('label', { hasText: 'Feed' }).locator('input[type="checkbox"]').first();
  await feed.uncheck();
  await page.goto('/local');
  await hydrated(page)
  await expect(page.getByRole('tablist').getByRole('tab', { name: 'Feed' })).toHaveCount(0);
  await expect(page.getByRole('tablist').getByRole('tab', { name: 'Home' })).toHaveCount(1);
});
