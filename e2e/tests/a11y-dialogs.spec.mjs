//! The image viewer's modal contract: a named dialog, Tab trapped inside it, and focus
//! returned to the picture that opened it.

import { expect, test } from '@playwright/test'

import { hydrated, signedIn, status, stubApi } from '../fixtures.mjs'

test.use({ viewport: { width: 1400, height: 900 } })

/** One picture attachment, in the shape the instance publishes. */
function picture(id, description, filename) {
  return {
    id,
    type: 'image',
    url: `https://files.example/${filename}`,
    preview_url: `https://files.example/${filename}`,
    description,
    meta_width: 800,
    meta_height: 600,
  }
}

test('the image viewer traps Tab, closes on Escape, and returns focus to the picture', async ({
  page,
}) => {
  await stubApi(page, {
    statuses: [
      status({
        content: '<p>Two pictures.</p>',
        media_attachments: [
          picture('m1', 'First picture', 'one.png'),
          picture('m2', 'Second picture', 'two.png'),
        ],
      }),
    ],
  })
  await signedIn(page)
  await page.goto('/')
  await hydrated(page)

  const tile = page.getByRole('button', { name: 'First picture' })
  await tile.click()

  const dialog = page.getByRole('dialog', { name: 'Image viewer' })
  await expect(dialog).toBeVisible()
  const close = dialog.getByRole('button', { name: 'Close' })
  const previous = dialog.getByRole('button', { name: 'Previous image' })
  const next = dialog.getByRole('button', { name: 'Next image' })
  await expect(close).toBeFocused()

  // The three controls cycle inside the viewer: Tab wraps from the last back to Close,
  // and Shift+Tab wraps from Close to the last.
  await page.keyboard.press('Tab')
  await expect(previous).toBeFocused()
  await page.keyboard.press('Tab')
  await expect(next).toBeFocused()
  await page.keyboard.press('Tab')
  await expect(close).toBeFocused()
  await page.keyboard.press('Shift+Tab')
  await expect(next).toBeFocused()

  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  await expect(tile).toBeFocused()
})

test('the Close button closes the viewer and returns focus to the picture', async ({ page }) => {
  await stubApi(page, {
    statuses: [
      status({
        content: '<p>One picture.</p>',
        media_attachments: [picture('m1', 'First picture', 'one.png')],
      }),
    ],
  })
  await signedIn(page)
  await page.goto('/')
  await hydrated(page)

  const tile = page.getByRole('button', { name: 'First picture' })
  await tile.click()

  const dialog = page.getByRole('dialog', { name: 'Image viewer' })
  await expect(dialog).toBeVisible()
  await dialog.getByRole('button', { name: 'Close' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(tile).toBeFocused()
})
