use url::Url;

const EXACT_TRACKING_PARAMS: &[&str] = &[
    "fbclid",
    "gclid",
    "dclid",
    "gbraid",
    "wbraid",
    "msclkid",
    "yclid",
    "twclid",
    "igshid",
    "si",
    "mc_cid",
    "mc_eid",
    "ref_src",
    "ref_url",
    "spm",
    "_hsenc",
    "_hsmi",
    "mkt_tok",
    "oly_enc_id",
    "oly_anon_id",
    "vero_id",
    "vero_conv",
    "wickedid",
    "rb_clickid",
    "s_cid",
    "icid",
    "ncid",
];

fn is_tracking_param(key: &str) -> bool {
    let lc = key.to_ascii_lowercase();
    if lc.starts_with("utm_") || lc.starts_with("ga_") || lc.starts_with("hsa_") {
        return true;
    }
    EXACT_TRACKING_PARAMS.contains(&lc.as_str())
}

/// Strips common analytics & click-ID query parameters (e.g. `utm_*`, `fbclid`, `gclid`, `si`)
/// while preserving functional parameters like YouTube's `v=`, `t=`, `list=`, or search `q=`.
/// Returns `(cleaned_url, removed_count)`.
pub fn strip_tracking_params(url_str: &str) -> (String, usize) {
    let Ok(mut parsed) = Url::parse(url_str) else {
        return (url_str.to_string(), 0);
    };
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return (url_str.to_string(), 0);
    }
    if parsed.query().is_none() {
        return (url_str.to_string(), 0);
    }

    let pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    let original_len = pairs.len();
    let kept: Vec<(String, String)> = pairs
        .into_iter()
        .filter(|(k, _)| !is_tracking_param(k))
        .collect();
    let removed = original_len.saturating_sub(kept.len());

    if removed == 0 {
        return (url_str.to_string(), 0);
    }

    if kept.is_empty() {
        parsed.set_query(None);
    } else {
        let mut qp = parsed.query_pairs_mut();
        qp.clear();
        for (k, v) in kept {
            qp.append_pair(&k, &v);
        }
    }
    (parsed.to_string(), removed)
}

/// Lightweight script that clicks "Reject All" / "Decline" on common GDPR/CMP cookie banners
/// and hides stubborn consent overlays without breaking scrolling or logins.
pub const COOKIE_AUTO_REJECT_JS: &str = r#"
(() => {
  if (window.__wbCookieRejectInstalled) return;
  window.__wbCookieRejectInstalled = true;

  const REJECT_SELECTORS = [
    '#onetrust-reject-all-handler',
    '#CybotCookiebotDialogBodyButtonDecline',
    '#didomi-notice-disagree-button',
    '.didomi-continue-without-agreeing',
    'button[data-testid="reject-all"]',
    'button[data-cky-tag="reject-button"]',
    '.cky-btn-reject',
    '.qc-cmp2-summary-buttons button[mode="secondary"]',
    '.cmpboxbtnno',
    '#ez-cookie-dialog-wrapper .ez-decline-btn',
    'button[aria-label*="Reject all" i]',
    'button[aria-label*="Decline all" i]',
    'form[action*="consent.google"] button[value="false"]',
    'button.sp_choice_type_13',
  ];

  const BANNER_CONTAINERS = [
    '#onetrust-banner-sdk',
    '#CybotCookiebotDialog',
    '#didomi-host',
    '.cky-consent-container',
    '.fc-consent-root',
    '#cookie-law-info-bar',
    '.cookie-consent-banner',
    '.cc-window',
  ];

  const REJECT_TEXT = /^(reject all|decline all|decline|deny all|only necessary|necessary only|continue without accepting|refuse all|tout refuser)$/i;

  let attempts = 0;
  let dismissed = false;

  function tryReject() {
    if (dismissed || attempts > 8) return;
    attempts++;

    for (let i = 0; i < REJECT_SELECTORS.length; i++) {
      const btn = document.querySelector(REJECT_SELECTORS[i]);
      if (btn && btn.offsetParent !== null) {
        try {
          btn.click();
          dismissed = true;
          return;
        } catch (_) {}
      }
    }

    // Fallback: look inside known cookie banner roots for a matching reject button
    for (let i = 0; i < BANNER_CONTAINERS.length; i++) {
      const root = document.querySelector(BANNER_CONTAINERS[i]);
      if (!root) continue;
      const btns = root.querySelectorAll('button, a[role="button"]');
      for (const b of btns) {
        const txt = (b.textContent || '').trim();
        if (REJECT_TEXT.test(txt) && b.offsetParent !== null) {
          try {
            b.click();
            dismissed = true;
            return;
          } catch (_) {}
        }
      }
    }
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', () => {
      setTimeout(tryReject, 250);
      setTimeout(tryReject, 1200);
      setTimeout(tryReject, 2600);
    }, { once: true });
  } else {
    setTimeout(tryReject, 250);
    setTimeout(tryReject, 1200);
    setTimeout(tryReject, 2600);
  }
})();
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_tracking_params_while_keeping_functional_ones() {
        let (clean, n) = strip_tracking_params(
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&si=abc123&utm_source=twitter&t=42",
        );
        assert_eq!(n, 2);
        assert_eq!(clean, "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42");

        let (clean2, n2) = strip_tracking_params("https://example.com/article?fbclid=xyz&gclid=123");
        assert_eq!(n2, 2);
        assert_eq!(clean2, "https://example.com/article");

        let (clean3, n3) = strip_tracking_params("https://docs.rs/tauri/latest");
        assert_eq!(n3, 0);
        assert_eq!(clean3, "https://docs.rs/tauri/latest");
    }
}
