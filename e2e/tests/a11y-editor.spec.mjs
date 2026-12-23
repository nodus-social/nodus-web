//! The composer editor's lifecycle: the wrapper stops claiming to be a textbox once
//! ProseMirror mounts, and leaving while its bundle loads disposes without panicking.

import { expect, test } from '@playwright/test'

import { hydrated, signedIn, status, stubApi } from '../fixtures.mjs'

test.use({ viewport: { width: 1400, height: 900 } })

test('the composer wrapper becomes a group and leaves the tab order once mounted', async ({
  page,
}) => {
  await stubApi(page, { statuses: [status()] })
  await signedIn(page)
  await page.goto('/')
  await hydrated(page)

  const body = page.locator('#nodus-composer-body')
  await body.click()
  await expect(body.locator('.ProseMirror')).toBeVisible()
  await expect(body).toHaveAttribute('role', 'group')
  await expect(body).toHaveAttribute('tabindex', '-1')
})

test('leaving the composer while the editor bundle loads does not panic', async ({ page }) => {
  const crashes = []
  page.on('pageerror', (error) => crashes.push(String(error)))
  page.on('console', (message) => {
    if (message.type() === 'error' && /panicked|RuntimeError|unreachable/i.test(message.text())) {
      crashes.push(message.text())
    }
  })

  await page.route('**/vendor/editor.js', async (route) => {
    await new Promise((resolve) => setTimeout(resolve, 400))
    await route.continue()
  })
  await stubApi(page, { statuses: [status()] })
  await signedIn(page)
  const requested = page.waitForRequest('**/vendor/editor.js')
  await page.goto('/')
  await hydrated(page)
  await requested

  // Leave before the delayed bundle arrives, disposing the composer's signals.
  await page.getByRole('navigation').getByRole('link', { name: 'Notifications' }).click()
  await expect(page).toHaveURL(/\/notifications$/)
  await expect(page.getByRole('heading', { name: 'Notifications' })).toBeVisible()

  await page.waitForTimeout(700)
  expect(crashes, crashes.join('\n')).toEqual([])
})
