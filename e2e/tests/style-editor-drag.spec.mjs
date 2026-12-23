//! Reordering in the styling editor is a real mouse drag, not just a pair of events.
//!
//! The editor's rows are draggable as a whole and their hover verbs sit over the row's right
//! edge, so this spec starts the drag from the row's centre: that is the point the overlay
//! used to swallow, and the point a reader naturally grabs.

import { expect, test } from '@playwright/test'

import { hydrated, signedIn, stubApi } from '../fixtures.mjs'

test.use({ viewport: { width: 1400, height: 900 } })

test('dragging a rail entry onto the next entry moves it after that entry', async ({
  page,
}) => {
  test.skip(test.info().project.name !== 'desktop', 'the rail is drawn at xl and up')
  await stubApi(page)
  await signedIn(page)
  await page.goto('/settings/styling/editor')
  await hydrated(page)

  const read = page.locator('[data-nav-rail="read"]')
  const rows = read.locator('[data-nav-drag]')
  const source = rows.filter({ hasText: 'Home' }).first()
  const target = rows.filter({ hasText: 'Messages' }).first()
  await expect(source).toBeVisible()
  await expect(target).toBeVisible()

  const from = await source.boundingBox()
  const to = await target.boundingBox()
  if (!from || !to) throw new Error('the read rail rows have no boxes to drag between')

  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2)
  await page.mouse.down()
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2 + 8, {
    steps: 4,
  })
  await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 12 })
  await expect(read.locator('[data-drop-says]').first()).toBeVisible()
  await page.mouse.up()

  // Notifications is drawn as the bell above the categories, not as a row inside the
  // read category, so only Home and Messages are draggable here.
  await expect
    .poll(() => read.locator('[data-nav-drag] span.truncate').allTextContents())
    .toEqual(['Messages', 'Home'])
})
