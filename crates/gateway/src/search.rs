use std::collections::BTreeSet;

use serde::Serialize;

/// Split text the same way chunk ranking does: lowercase words and numbers.
pub fn query_terms(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            for lower in ch.to_lowercase() {
                cur.push(lower);
            }
        } else if !cur.is_empty() {
            out.insert(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.insert(cur);
    }
    out
}

/// `0` is the proto3 and JSON stand-in for "unset". Search uses 5.
pub fn requested_top_k(top_k: u32) -> usize {
    if top_k == 0 {
        5
    } else {
        top_k as usize
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Document {
    pub id: String,
    pub tenant_id: String,
    pub title: String,
    pub body: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Hit {
    pub document_id: String,
    pub title: String,
    pub snippet: String,
    pub tenant_id: String,
}

#[derive(Clone, Debug)]
pub struct CollectionStore {
    docs: Vec<Document>,
}

impl CollectionStore {
    pub fn demo() -> Self {
        Self {
            docs: vec![
                Document {
                    id: "doc-acme-forecast".into(),
                    tenant_id: "11111111-1111-1111-1111-111111111111".into(),
                    title: "Acme Q3 forecast".into(),
                    body: "Industrial adhesives revenue up 12 percent. Plant A holds the confidential Acme SKU mix."
                        .into(),
                },
                Document {
                    id: "doc-acme-policy".into(),
                    tenant_id: "11111111-1111-1111-1111-111111111111".into(),
                    title: "Acme expense policy".into(),
                    body: "Acme employees submit receipts in the finance collection. Travel over 50,000 yen needs VP sign-off."
                        .into(),
                },
                Document {
                    id: "doc-nw-forecast".into(),
                    tenant_id: "22222222-2222-2222-2222-222222222222".into(),
                    title: "Northwind Q3 forecast".into(),
                    body: "Tea export volume declined 4 percent. Northwind warehouse B remains the only source for blend 7."
                        .into(),
                },
                Document {
                    id: "doc-nw-policy".into(),
                    tenant_id: "22222222-2222-2222-2222-222222222222".into(),
                    title: "Northwind expense policy".into(),
                    body: "Northwind field staff file expenses weekly. Blend formulas stay inside the Northwind collection."
                        .into(),
                },
            ],
        }
    }

    pub fn list(&self, tenant_id: &str) -> Vec<Hit> {
        if tenant_id.is_empty() {
            return Vec::new();
        }
        self.docs
            .iter()
            .filter(|d| d.tenant_id == tenant_id)
            .map(|d| Hit {
                document_id: d.id.clone(),
                title: d.title.clone(),
                snippet: d.body.clone(),
                tenant_id: d.tenant_id.clone(),
            })
            .collect()
    }

    pub fn search(&self, tenant_id: &str, query: &str, top_k: usize) -> Vec<Hit> {
        let wanted = query_terms(query);
        if wanted.is_empty() || tenant_id.is_empty() {
            return Vec::new();
        }
        let mut scored: Vec<(usize, usize, Hit)> = Vec::new();
        for (index, doc) in self.docs.iter().enumerate() {
            if doc.tenant_id != tenant_id {
                continue;
            }
            let passage = format!("{} {}", doc.title, doc.body);
            let score = wanted.intersection(&query_terms(&passage)).count();
            if score == 0 {
                continue;
            }
            scored.push((
                score,
                index,
                Hit {
                    document_id: doc.id.clone(),
                    title: doc.title.clone(),
                    snippet: doc.body.clone(),
                    tenant_id: doc.tenant_id.clone(),
                },
            ));
        }
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let k = top_k.clamp(1, 20);
        scored.into_iter().take(k).map(|(_, _, hit)| hit).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acme_search_never_returns_northwind() {
        let store = CollectionStore::demo();
        let hits = store.search(
            "11111111-1111-1111-1111-111111111111",
            "forecast",
            10,
        );
        assert!(!hits.is_empty());
        assert!(hits.iter().all(|h| h.tenant_id.starts_with("1111")));
        assert!(hits.iter().all(|h| !h.snippet.to_lowercase().contains("northwind")));
        assert!(hits.iter().all(|h| !h.snippet.to_lowercase().contains("tea export")));
    }

    #[test]
    fn northwind_search_never_returns_acme() {
        let store = CollectionStore::demo();
        let hits = store.search(
            "22222222-2222-2222-2222-222222222222",
            "forecast",
            10,
        );
        assert!(!hits.is_empty());
        assert!(hits.iter().all(|h| h.tenant_id.starts_with("2222")));
        assert!(hits.iter().all(|h| !h.snippet.to_lowercase().contains("acme")));
        assert!(hits.iter().all(|h| !h.snippet.to_lowercase().contains("adhesives")));
    }

    #[test]
    fn zero_top_k_uses_the_default_page() {
        assert_eq!(requested_top_k(0), 5);
        assert_eq!(requested_top_k(8), 8);
    }

    #[test]
    fn spaced_words_find_the_acme_forecast() {
        let store = CollectionStore::demo();
        let hits = store.search(
            "11111111-1111-1111-1111-111111111111",
            "adhesives plant",
            5,
        );
        assert!(!hits.is_empty());
        assert_eq!(hits[0].document_id, "doc-acme-forecast");
        assert!(hits.iter().all(|h| h.tenant_id.starts_with("1111")));
        assert!(hits
            .iter()
            .all(|h| !h.snippet.to_lowercase().contains("northwind")));
    }

    #[test]
    fn empty_tenant_returns_nothing() {
        let store = CollectionStore::demo();
        assert!(store.search("", "forecast", 10).is_empty());
        assert!(store.list("").is_empty());
    }

    #[test]
    fn list_is_tenant_scoped() {
        let store = CollectionStore::demo();
        let acme = store.list("11111111-1111-1111-1111-111111111111");
        assert_eq!(acme.len(), 2);
        assert!(acme.iter().all(|h| h.title.contains("Acme")));
        let north = store.list("22222222-2222-2222-2222-222222222222");
        assert_eq!(north.len(), 2);
        assert!(north.iter().all(|h| h.title.contains("Northwind")));
    }
}
