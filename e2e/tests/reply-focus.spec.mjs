//! A cold `...#reply` load: the reply composer's async editor must own the caret once it
//! mounts, not leave focus on the wrapper that stood in for it while the bundle loaded.

import { expect, test } from '@playwright/test'

import { hydrated, signedIn, status, stubApi, stubPublicApi } from '../fixtures.mjs'

test.use({ viewport: { width: 1400, height: 900 } })

test('opening a thread at #reply focuses the ProseMirror editor', async ({ page }) => {
  await stubApi(page, { statuses: [status()] })
  await stubPublicApi(page, { status: status() })
  await signedIn(page)
  await page.goto('/status/100#reply')
  await hydrated(page)

  const editor = page.locator('#reply .ProseMirror[contenteditable="true"]')
  await expect(editor).toBeVisible()

  await expect
    .poll(() =>
      page.evaluate(() => {
        const active = document.activeElement
        return Boolean(
          active &&
            active.getAttribute('contenteditable') === 'true' &&
            active.closest('#reply'),
        )
      }),
    )
    .toBe(true)
})
