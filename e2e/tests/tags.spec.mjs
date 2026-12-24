//! Tags: a hashtag is a place with a header, a timeline and a subscription of its own.
//!
//! The follow verb is the interesting part: the button shows what the instance answered,
//! never what was clicked, so these tests make the instance answer and then read the button.

import { expect, test } from '@playwright/test'

import { hydrated, signedIn, status, stubApi } from '../fixtures.mjs'

test('an inline hashtag link in a post opens that tag', async ({ page }) => {
  await stubApi(page, {
    statuses: [
      status({
        content:
          '<p>Filed under <a href="https://stub.instance/tags/rust">#rust</a>.</p>',
        tags: [{ name: 'rust', url: 'https://stub.instance/tags/rust' }],
      }),
    ],
  })
  await signedIn(page)
  await page.goto('/')
  await hydrated(page)

  // The inline hashtag is the in-app link: the sanitizer rewrites the remote tag address
  // to `/tags/rust` and marks it a hashtag, so clicking it lands on the tag screen instead
  // of a second chip or a new tab. Query the anchor itself: the card's body wrapper is a
  // press target with `role="link"` whose name includes the same text.
  const link = page.locator('a.hashtag', { hasText: '#rust' }).first()
  await expect(link).toBeVisible()
  await expect(link).toHaveAttribute('href', '/tags/rust')
  await link.click()
  await expect(page).toHaveURL(/\/tags\/rust$/)
  await expect(page.getByRole('heading', { name: '#rust' })).toBeVisible()
  await expect(page.getByText('Filed under #rust.')).toBeVisible()
})

test('following a tag shows the state the instance returned', async ({ page }) => {
  await stubApi(page, { statuses: [status({ content: '<p>Tagged rust.</p>' })] })
  await signedIn(page)
  await page.goto('/tags/rust')
  await hydrated(page)

  // Exact: the boost verb's own name ("Boost to your followers") contains "follow".
  await page.getByRole('button', { name: 'Follow', exact: true }).click()
  await expect(page.getByRole('button', { name: 'Unfollow', exact: true })).toBeVisible()

  await page.getByRole('button', { name: 'Unfollow', exact: true }).click()
  await expect(page.getByRole('button', { name: 'Follow', exact: true })).toBeVisible()
})

test('a tag nobody has posted with says so instead of showing an empty list', async ({ page }) => {
  await stubApi(page, { statuses: [] })
  await signedIn(page)
  await page.goto('/tags/quiet')
  await hydrated(page)

  await expect(page.getByText('Nobody has posted with #quiet yet.')).toBeVisible()
})
