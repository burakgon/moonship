package com.bgnresearch.moonship

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class LinkQuestionTest {
    /** What an agent or a stranger wrote opens a page or a letter, and no other app. */
    @Test fun wordsLeadOutToPagesAndLettersAlone() {
        for (link in listOf("https://example.com/a?b=c#d", "http://localhost:3000", "HTTPS://EXAMPLE.COM", "mailto:hello@example.com", "MailTo:a@b.c"))
            assertTrue(link, leadsOut(link))
        for (link in listOf("tel:+905550000000", "sms:123", "intent://scan/#Intent;scheme=zxing;end", "market://details?id=a.b", "file:///etc/hosts",
            "content://settings/system", "javascript:alert(1)", "moonship://pair", "https://user:secret@example.com", "#usage", "src/draw.rs:12", "",
            "mailto:a@b.c\nBcc: d@e.f"))
            assertFalse(link, leadsOut(link))
    }
}
