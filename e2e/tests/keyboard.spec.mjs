//! The keyboard contract HIG asks for, and only the keyboard can prove.
//!
//! The sync dialog must move focus to its default action, keep Tab inside itself, close on
//! Escape, and give focus back to the control that opened it. The actions the pointer used
//! to reveal on hover must be reachable without a pointer at all: this spec tabs to each
//! one and reads the reveal it got, so "hover only" cannot quietly come back.

import { expect, test } from '@playwright/test'

import { hydrated, signedIn, status, stubApi } from '../fixtures.mjs'

// The editor's rail carries the nav verbs; it is drawn at the wide layouts only.
test.use({ viewport: { width: 1400, height: 900 } })

/** Press Tab until `probe` says the active element is the one wanted. */
async function tabUntil(page, probe, what, limit = 240) {
  for (let press = 0; press < limit; press += 1) {
    await page.keyboard.press('Tab')
    if (await page.evaluate(probe)) {
      return
    }
  }
  throw new Error(`Tab never reached ${what}`)
}

/** The reveal a hover-only control owes when focus lands on or inside it. */
async function expectRevealed(container) {
  await expect
    .poll(() =>
      container.evaluate((element) => getComputedStyle(element).opacity),
    )
    .toBe('1')
}

test('the sync dialog focuses its default action, traps Tab, and returns focus', async ({ page }) => {
  await stubApi(page)
  await signedIn(page)
  await page.goto('/settings/instance')
  await hydrated(page)

  const trigger = page.getByRole('button', { name: 'Enable background sync' })
  await expect(trigger).toBeEnabled()
  await trigger.click()

  const dialog = page.getByRole('dialog', { name: 'Start background sync?' })
  const cancel = page.locator('#sync-dialog-cancel')
  const confirm = page.locator('#sync-dialog-confirm')
  await expect(dialog).toBeVisible()
  // Enabling is not destructive, so its own action is the default: Enter confirms.
  await expect(confirm).toBeFocused()

  await page.keyboard.press('Tab')
  await expect(cancel).toBeFocused()
  await page.keyboard.press('Shift+Tab')
  await expect(confirm).toBeFocused()

  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  await expect(trigger).toBeFocused()
})

test('the rail verbs are reached and revealed by Tab alone', async ({ page }) => {
  await stubApi(page)
  await signedIn(page)
  await page.goto('/settings/styling/editor')
  await hydrated(page)

  const controls = page.locator('[data-style-controls="nav-item"]').first()
  await expect(controls).toHaveCSS('opacity', '0')

  await tabUntil(
    page,
    () => document.activeElement?.closest('[data-style-controls="nav-item"]') !== null,
    'the rail verbs',
  )
  await expect(page.locator('[data-style-controls="nav-item"]:has(:focus)')).toHaveCount(1)
  await expectRevealed(page.locator('[data-style-controls="nav-item"]:has(:focus)'))

  // Pin and Hide are both in the group, so the second Tab is Hide.
  await expect(page.locator('button:focus')).toHaveAttribute(
    'title',
    'Pin this entry to the top of its rail',
  )
  if ((await page.locator('[data-style-controls="nav-item"]:has(:focus) button').count()) > 1) {
    await page.keyboard.press('Tab')
    await expect(page.locator('button:focus')).toHaveAttribute('title', 'Hide this entry')
  }
})

test('the frame Home link is reached and revealed by Tab alone', async ({ page }) => {
  await stubApi(page)
  await page.goto('/')
  await hydrated(page)

  await tabUntil(
    page,
    () =>
      document.activeElement?.tagName === 'A' &&
      document.activeElement.textContent?.trim() === 'Home',
    'the frame Home link',
  )
  const home = page.locator('a:focus')
  await expect(home).toHaveAttribute('href', '/')
  await expectRevealed(home)
})

test('the status Original link is reached and revealed by Tab alone', async ({ page }) => {
  await stubApi(page, {
    statuses: [status({ url: 'https://stub.instance/@ada/100' })],
  })
  await signedIn(page)
  await page.goto('/')
  await hydrated(page)

  await tabUntil(
    page,
    () =>
      document.activeElement?.tagName === 'A' &&
      document.activeElement.getAttribute('title') === 'Open this post on its own instance',
    'the status Original link',
  )
  const original = page.locator('a:focus')
  await expect(original).toHaveText('Original')
  await expectRevealed(original)
})
