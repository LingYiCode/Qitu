// SPDX-License-Identifier: AGPL-3.0-only
use super::expression::Expression;
use super::{
    Asset, Edit, Folder, Library, now,
    store::valid_id,
    visual::{Point, distance, rgb},
};
use icu_normalizer::ComposingNormalizer;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, HashMap, HashSet},
};

const DAY: u64 = 86_400_000;

mod folder_counts;
mod tag_paths;
pub use tag_paths::TagPath;

#[cfg(test)]
mod regression;
#[cfg(test)]
mod tag_scope;

pub(super) fn normalize(text: &str) -> String {
    ComposingNormalizer::new_nfkc()
        .normalize(text)
        .trim()
        .to_lowercase()
}

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sort {
    #[default]
    Created,
    Modified,
    Name,
    Size,
    Rating,
    Area,
}

#[derive(Clone, Debug)]
pub struct Query {
    pub text: String,
    /// Sidebar navigation survives clearing the filters below.
    pub tags: Vec<String>,
    /// Optional navigation by exact tag or any valid descendant. Never saved in v1.
    pub tag_path: String,
    pub required_tags: Vec<String>,
    pub excluded_tags: Vec<String>,
    pub folder: String,
    pub smart: String,
    pub rating: u8,
    pub favorite: bool,
    pub recent: bool,
    pub untagged: bool,
    /// Optional tag presence within the active scope. The sidebar's global
    /// untagged category is a scope of its own and survives clearing filters.
    pub has_tags: Option<bool>,
    pub unfiled: bool,
    pub trash: bool,
    pub color: String,
    pub tolerance: f32,
    pub similar: String,
    pub ext: String,
    pub shape: String,
    pub sort: Sort,
    pub descending: bool,
}
impl Default for Query {
    fn default() -> Self {
        Self {
            text: String::new(),
            tags: vec![],
            tag_path: String::new(),
            required_tags: vec![],
            excluded_tags: vec![],
            folder: String::new(),
            smart: String::new(),
            rating: 0,
            favorite: false,
            recent: false,
            untagged: false,
            has_tags: None,
            unfiled: false,
            trash: false,
            color: String::new(),
            tolerance: 18.0,
            similar: String::new(),
            ext: String::new(),
            shape: String::new(),
            sort: Sort::Created,
            descending: true,
        }
    }
}
impl Query {
    pub fn has_media_filters(&self) -> bool {
        self.has_tags.is_some()
            || !self.required_tags.is_empty()
            || !self.excluded_tags.is_empty()
            || self.rating != 0
            || !self.shape.is_empty()
            || !self.color.is_empty()
            || !self.ext.is_empty()
    }

    /// Leave search text, navigation scope and ordering intact. Retain the
    /// previous query for the back button, as with any other filter change.
    pub fn without_media_filters(&self) -> Self {
        Self {
            has_tags: None,
            required_tags: vec![],
            excluded_tags: vec![],
            rating: 0,
            shape: String::new(),
            color: String::new(),
            ext: String::new(),
            ..self.clone()
        }
    }

    /// A dynamic tag path has no v1 representation. Return an invalid filter
    /// in that case so callers cannot accidentally save a broader view.
    /// Use Library::filters_for_save for a user-facing explanation.
    pub fn filters(&self) -> Value {
        if !self.tag_path.is_empty() {
            return Value::Null;
        }
        let scope = if self.trash {
            "trash"
        } else if self.favorite {
            "starred"
        } else if self.recent {
            "recent"
        } else if self.untagged {
            "untagged"
        } else if self.unfiled {
            "loose"
        } else if !self.folder.is_empty() {
            "folder"
        } else {
            "all"
        };
        let rules: Vec<_> = self.tag_presence_rule().into_iter().collect();
        let tags = merged_tags(&self.tags, &self.required_tags);
        json!({"scope":scope,"folder":self.folder,"text":self.text,"tags":tags,"ext":self.ext,"shape":self.shape,
            "rating":self.rating,"minWidth":0,"minHeight":0,"color":self.color,"tolerance":self.tolerance,
            "similar":self.similar,"field":"all","tagMode":"all","omitTags":self.excluded_tags,"direct":false,"rules":rules,"match":"all"})
    }

    fn tag_presence_rule(&self) -> Option<Value> {
        self.has_tags
            .filter(|&present| !present || self.required_tags.is_empty())
            .map(tag_rule)
    }
}

// v1 matches the original spellings. Preserve the order and even repeated
// entries in saved arrays, adding only distinct new constraints.
fn merged_tags<'a>(saved: &'a [String], extra: &'a [String]) -> Vec<&'a String> {
    let mut seen: HashSet<_> = saved.iter().collect();
    saved
        .iter()
        .chain(extra.iter().filter(|&tag| seen.insert(tag)))
        .collect()
}

fn tag_rule(present: bool) -> Value {
    let op = if present { "present" } else { "empty" };
    json!({"field":"tags","op":op,"value":""})
}

#[derive(Default, Debug, Eq, PartialEq)]
pub struct Counts {
    pub all: usize,
    pub recent: usize,
    pub favorite: usize,
    pub untagged: usize,
    pub unfiled: usize,
    pub trash: usize,
    pub tags: BTreeMap<String, usize>,
    pub folders: BTreeMap<String, usize>,
}

impl Counts {
    pub(super) fn replace_tags(&mut self, old: &[String], new: &[String]) -> Option<()> {
        self.untagged =
            self.untagged.checked_sub(usize::from(old.is_empty()))? + usize::from(new.is_empty());
        // A repeated spelling only leaves the sidebar on its last removal.
        let old: HashSet<_> = old.iter().collect();
        let new: HashSet<_> = new.iter().collect();
        for &tag in old.difference(&new) {
            let count = self.tags.get_mut(tag)?;
            *count = count.checked_sub(1)?;
            if *count == 0 {
                self.tags.remove(tag);
            }
        }
        for &tag in new.difference(&old) {
            if let Some(count) = self.tags.get_mut(tag) {
                *count += 1;
            } else {
                self.tags.insert(tag.clone(), 1);
            }
        }
        Some(())
    }
}

pub(super) fn subtree<'a>(folders: &'a [Folder], id: &'a str) -> HashSet<&'a str> {
    let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
    for f in folders {
        children.entry(&f.parent).or_default().push(&f.id);
    }
    let mut result = HashSet::new();
    let mut stack = vec![id];
    while let Some(next) = stack.pop() {
        if result.insert(next)
            && let Some(kids) = children.get(next)
        {
            stack.extend(kids);
        }
    }
    result
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Filters {
    scope: String,
    folder: String,
    text: String,
    tags: Vec<String>,
    ext: String,
    #[serde(default)]
    shape: String,
    rating: f64,
    min_width: f64,
    min_height: f64,
    color: String,
    tolerance: f32,
    similar: String,
    #[serde(default)]
    field: String,
    #[serde(default)]
    tag_mode: String,
    #[serde(default)]
    omit_tags: Vec<String>,
    #[serde(default)]
    direct: bool,
    #[serde(default)]
    rules: Vec<Rule>,
    #[serde(default, rename = "match")]
    combine: String,
}
#[derive(Deserialize)]
struct Rule {
    field: String,
    op: String,
    value: String,
}

pub(super) fn valid_filters(value: &Value) -> bool {
    let Ok(f) = Filters::deserialize(value) else {
        return false;
    };
    matches!(
        f.scope.as_str(),
        "all" | "recent" | "starred" | "loose" | "untagged" | "trash" | "folder"
    ) && matches!(
        f.field.as_str(),
        "" | "all" | "name" | "tags" | "note" | "source" | "marks"
    ) && matches!(f.tag_mode.as_str(), "" | "all" | "any" | "exact")
        && matches!(f.combine.as_str(), "" | "any" | "all")
        && f.rating >= 0.0
        && f.tolerance >= 0.0
        && f.min_width >= 0.0
        && f.min_height >= 0.0
        && (f.color.is_empty() || rgb(&f.color).is_some())
        && (f.similar.is_empty() || valid_id(&f.similar))
        && f.rules.len() <= 20
        && f.rules.iter().all(Rule::valid)
}

impl Filters {
    fn refine_tags(&self, q: &Query, out: &mut Value) -> Result<(), &'static str> {
        if !q.excluded_tags.is_empty() {
            out["omitTags"] = json!(merged_tags(&self.omit_tags, &q.excluded_tags));
        }
        if q.required_tags.is_empty() {
            return Ok(());
        }
        let mut saved = self.tags.as_slice();
        // An empty v1 tags array imposes no restriction, including in exact mode.
        match self.tag_mode.as_str() {
            "" | "all" => {}
            "any" | "exact" if saved.is_empty() => out["tagMode"] = json!("all"),
            "exact" => {
                let labels: HashSet<_> = saved.iter().collect();
                if q.required_tags.iter().all(|t| labels.contains(t)) {
                    return Ok(());
                }
                return Err(
                    "原智能文件夹要求标签完全一致，无法再添加其他必含标签。请从原目录筛选。",
                );
            }
            "any" => {
                // (A OR B) AND A needs only A. Otherwise all remaining
                // alternatives must be the same label to fit a flat AND.
                let required: HashSet<_> = q.required_tags.iter().collect();
                if saved.iter().any(|t| required.contains(t)) {
                    saved = &[];
                } else {
                    let omitted: HashSet<_> =
                        self.omit_tags.iter().chain(&q.excluded_tags).collect();
                    let mut possible = saved.iter().filter(|&t| !omitted.contains(t));
                    if let Some(first) = possible.next() {
                        if possible.any(|t| t != first) {
                            return Err(
                                "原智能文件夹要求命中任一标签，无法同时保存其他必含标签。请从原目录筛选。",
                            );
                        }
                        saved = std::slice::from_ref(first);
                    }
                }
                out["tagMode"] = json!("all");
            }
            _ => return Err("无法读取原智能文件夹的标签条件。"),
        }
        out["tags"] = json!(merged_tags(saved, &q.required_tags));
        Ok(())
    }

    fn as_query(&self) -> Query {
        Query {
            text: self.text.clone(),
            tags: self.tags.clone(),
            folder: if self.scope == "folder" {
                self.folder.clone()
            } else {
                String::new()
            },
            favorite: self.scope == "starred",
            recent: self.scope == "recent",
            untagged: self.scope == "untagged",
            unfiled: self.scope == "loose",
            trash: self.scope == "trash",
            rating: self.rating.ceil() as u8,
            ext: self.ext.clone(),
            shape: self.shape.clone(),
            color: self.color.clone(),
            tolerance: self.tolerance,
            similar: self.similar.clone(),
            ..Default::default()
        }
    }
}

struct Test<'a> {
    q: &'a Query,
    excluded: &'a [String],
    excluded_set: Option<HashSet<&'a str>>,
    folders: Option<HashSet<&'a str>>,
    color: Option<Point>,
    terms: Option<Expression>,
    rules: Vec<RuleTest<'a>>,
    more: Option<&'a Filters>,
    since: u64,
}
impl<'a> Test<'a> {
    fn new(q: &'a Query, folders: &'a [Folder], more: Option<&'a Filters>, since: u64) -> Self {
        let folders = (!q.folder.is_empty()).then(|| {
            if more.is_some_and(|f| f.direct) {
                HashSet::from([q.folder.as_str()])
            } else {
                subtree(folders, &q.folder)
            }
        });
        let terms = Expression::compile(&q.text);
        // Long exclusion lists need only one lookup per asset label. Keep
        // the common short lists allocation-free, including saved queries.
        let excluded = more.map_or(&q.excluded_tags, |f| &f.omit_tags);
        let excluded_set =
            (excluded.len() > 8).then(|| excluded.iter().map(String::as_str).collect());
        let rules = more
            .into_iter()
            .flat_map(|f| &f.rules)
            .map(|rule| rule.compile(since + 7 * DAY))
            .collect();
        Self {
            q,
            excluded,
            excluded_set,
            folders,
            terms,
            rules,
            more,
            since,
            color: rgb(&q.color),
        }
    }
    fn matches(&self, a: &Asset, index: &super::index::TextIndex, i: usize) -> bool {
        let q = self.q;
        let tagged = !a.tags.is_empty();
        if q.rating != 0 && a.rating < q.rating
            || q.favorite && !a.entry.favorite
            || q.recent && a.created < self.since
            || q.untagged && tagged
            || q.has_tags.is_some_and(|required| required != tagged)
            || q.unfiled && !a.folders.is_empty()
        {
            return false;
        }
        if !q.shape.is_empty() {
            let (w, h) = (a.entry.width, a.entry.height);
            // v1 saved filters use "wide" for 2:1 and wider. Keep the
            // original square fallback for nonempty legacy shape values.
            if !match q.shape.as_str() {
                "landscape" => w > h,
                "portrait" => w < h,
                "wide" => w / 2 >= h,
                _ => w == h,
            } {
                return false;
            }
        }
        if let Some(folders) = &self.folders
            && !a.folders.iter().any(|f| folders.contains(f.as_str()))
        {
            return false;
        }
        if !q.ext.is_empty() {
            let video = matches!(a.ext.as_str(), "mp4" | "mov" | "m4v" | "webm");
            if !match q.ext.as_str() {
                "image" => !video,
                "video" => video,
                ext => ext == a.ext,
            } {
                return false;
            }
        }
        if !q.tag_path.is_empty()
            && !a
                .tags
                .iter()
                .any(|tag| tag_paths::matches(&q.tag_path, tag))
        {
            return false;
        }
        if !q.tags.is_empty() {
            let found = if self.more.is_some_and(|f| f.tag_mode == "any") {
                q.tags.iter().any(|t| a.tags.contains(t))
            } else {
                q.tags.iter().all(|t| a.tags.contains(t))
            };
            if !found
                || self
                    .more
                    .is_some_and(|f| f.tag_mode == "exact" && a.tags.len() != q.tags.len())
            {
                return false;
            }
        }
        if !q.required_tags.iter().all(|t| a.tags.contains(t)) {
            return false;
        }
        let excluded = match &self.excluded_set {
            Some(set) => a.tags.iter().any(|t| set.contains(t.as_str())),
            None => self.excluded.iter().any(|t| a.tags.contains(t)),
        };
        if excluded {
            return false;
        }
        if let Some(f) = self.more {
            let (w, h) = (a.entry.width, a.entry.height);
            if (w as f64) < f.min_width || (h as f64) < f.min_height {
                return false;
            }
            if !self.rules.is_empty() {
                let any = f.combine == "any";
                if self.rules.iter().any(|test| test(a) == any) != any {
                    return false;
                }
            }
        }
        if let Some(color) = self.color
            && !a
                .colors
                .iter()
                .any(|v| distance(v.lab(), color) <= q.tolerance.powi(2))
        {
            return false;
        }
        if let Some(test) = &self.terms {
            let field = self.more.map_or("all", |f| f.field.as_str());
            let value: &str = match field {
                "all" | "" => index.text(i),
                "name" => &index.file_name(i, a),
                _ => &search_text(a, field),
            };
            if !test.matches(value) {
                return false;
            }
        }
        true
    }
}

fn search_text(a: &Asset, field: &str) -> String {
    match field {
        "note" => normalize(&a.note),
        "source" => normalize(&a.source),
        "tags" => normalize(&a.tags.join("\n")),
        _ => {
            let mut text = String::new();
            if field != "marks" {
                text.push_str(&a.entry.title);
                text.push('.');
                text.push_str(&a.ext);
                for s in a.tags.iter().chain([&a.note, &a.source]) {
                    text.push('\n');
                    text.push_str(s);
                }
            }
            for m in &a.marks {
                if let Some(value) = m["text"].as_str() {
                    text.push('\n');
                    text.push_str(value);
                }
            }
            normalize(&text)
        }
    }
}

impl Library {
    /// A second tag-presence choice is redundant or contradictory in these scopes.
    pub fn fixed_tag_state(&self, q: &Query) -> Option<bool> {
        if q.untagged {
            return Some(false);
        }
        if !q.tag_path.is_empty() || !q.tags.is_empty() || !q.required_tags.is_empty() {
            return Some(true);
        }
        if q.smart.is_empty() {
            return None;
        }
        let f = &self.smart.iter().find(|s| s.id == q.smart)?.filters;
        if f["scope"] == "untagged" {
            return Some(false);
        }
        if f["tags"].as_array().is_some_and(|tags| !tags.is_empty()) {
            return Some(true);
        }
        let rules = f["rules"].as_array()?;
        let state = |rule: &Value| match (rule["field"].as_str()?, rule["op"].as_str()?) {
            ("tags", "empty") => Some(false),
            ("tags", "present" | "includes" | "exact") => Some(true),
            _ => None,
        };
        if f["match"] == "any" {
            let first = state(rules.first()?)?;
            rules
                .iter()
                .all(|r| state(r) == Some(first))
                .then_some(first)
        } else {
            rules.iter().find_map(state)
        }
    }

    /// A saved v1 smart folder has a single scope and one flat rule list.
    /// Preserve the original JSON (including unknown fields) when refining it.
    pub fn filters_for_save(&self, q: &Query) -> Result<Value, &'static str> {
        if !q.tag_path.is_empty() {
            return Err("智能文件夹暂不支持包含下级的标签路径，请改用精确标签后再保存。");
        }
        let scopes = [
            q.recent,
            q.favorite,
            q.trash,
            q.untagged,
            q.unfiled,
            !q.folder.is_empty(),
            !q.smart.is_empty(),
        ];
        if scopes.into_iter().filter(|scope| *scope).count() > 1
            || (!q.smart.is_empty() && !q.tags.is_empty())
        {
            return Err("无法同时保存两个素材范围，请从单个范围筛选。");
        }
        if q.smart.is_empty() {
            return Ok(q.filters());
        }
        let parent = self
            .smart
            .iter()
            .find(|s| s.id == q.smart)
            .ok_or("原智能文件夹不存在，请重新选择范围。")?;
        let base =
            Filters::deserialize(&parent.filters).map_err(|_| "无法读取原智能文件夹的条件。")?;
        let mut out = parent.filters.clone();
        base.refine_tags(q, &mut out)?;
        if Expression::compile(&q.text).is_some() {
            if Expression::compile(&base.text).is_some() {
                if normalize(&base.text) != normalize(&q.text)
                    || !matches!(base.field.as_str(), "" | "all")
                {
                    return Err("原智能文件夹已有其他搜索条件，无法再叠加搜索词。");
                }
            } else {
                out["text"] = json!(q.text);
                out["field"] = json!("all");
            }
        }
        for (field, old, new) in [
            ("shape", &base.shape, &q.shape),
            ("ext", &base.ext, &q.ext),
            ("color", &base.color, &q.color),
            ("similar", &base.similar, &q.similar),
        ] {
            if !new.is_empty() {
                if !old.is_empty() && old != new {
                    return Err("同一筛选项已有其他条件，无法叠加保存。请从原目录筛选。");
                }
                out[field] = json!(new);
            }
        }
        if !q.color.is_empty() {
            out["tolerance"] = json!(if base.color.is_empty() {
                q.tolerance
            } else {
                base.tolerance.min(q.tolerance)
            });
        }
        if f64::from(q.rating) > base.rating {
            out["rating"] = json!(q.rating);
        }
        if let Some(rule) = q.tag_presence_rule() {
            if base.combine == "any" && base.rules.len() > 1 {
                return Err("原智能文件夹包含多条“任一匹配”规则，无法再叠加保存标签状态。");
            }
            if base.rules.len() >= 20 {
                return Err("智能文件夹已有 20 条规则，无法再添加标签状态。");
            }
            if base.rules.is_empty() {
                out["rules"] = json!([]);
            }
            out["rules"]
                .as_array_mut()
                .ok_or("无法读取原智能文件夹的规则。")?
                .push(rule);
            out["match"] = json!("all");
        }
        Ok(out)
    }

    /// Apply a synchronous edit and refresh the active library's counters.
    /// A true result guarantees that the current query keeps the same rows in
    /// the same order. A failed commit leaves the cached counts untouched.
    pub fn apply_and_refresh(
        &mut self,
        ids: &[usize],
        edit: Edit,
        query: &Query,
        counts: &mut Option<Counts>,
    ) -> Result<bool, String> {
        let rating_or_favorite = matches!(edit, Edit::Favorite(_) | Edit::Rating(_));
        let tags = ids.len() <= 128
            && matches!(
                edit,
                Edit::Tags(_) | Edit::AddTags(_) | Edit::RemoveTags(_) | Edit::RemoveTagAt { .. }
            );
        let changed = self.apply(ids, edit)?;
        if let Some(counts) = counts {
            if rating_or_favorite {
                return Ok(self.refresh_rating_or_favorite(query, counts));
            }
            if tags && self.refresh_tag_counts(changed, counts).is_some() {
                // An older asset may have left the seven-day window since the
                // last edit. Check timestamps without touching tags or folders.
                let since = now().saturating_sub(7 * DAY);
                counts.recent = self
                    .assets
                    .iter()
                    .filter(|a| a.removed == 0 && a.created >= since)
                    .count();
                return Ok(query.text.is_empty()
                    && query.tags.is_empty()
                    && query.tag_path.is_empty()
                    && query.required_tags.is_empty()
                    && query.excluded_tags.is_empty()
                    && !query.untagged
                    && query.has_tags.is_none()
                    && self.stable_after_edit(query));
            }
        }
        *counts = Some(self.counts());
        Ok(false)
    }

    fn refresh_rating_or_favorite(&self, q: &Query, counts: &mut Counts) -> bool {
        // Recount from committed data, not requested IDs (duplicates, unchanged
        // values, trash). The rolling seven-day boundary can also move on edit.
        let since = now().saturating_sub(7 * DAY);
        counts.favorite = 0;
        counts.recent = 0;
        for a in &self.assets {
            if a.removed == 0 {
                counts.favorite += usize::from(a.entry.favorite);
                counts.recent += usize::from(a.created >= since);
            }
        }
        !q.favorite && q.rating == 0 && q.sort != Sort::Rating && self.stable_after_edit(q)
    }

    fn stable_after_edit(&self, q: &Query) -> bool {
        // Every edit updates modified. Smart folders can contain additional
        // metadata and date rules, even when the visible filter is empty.
        !q.recent
            && q.smart.is_empty()
            && q.similar.is_empty()
            && q.sort != Sort::Modified
            && (q.folder.is_empty() || self.folders.iter().any(|f| f.id == q.folder))
    }

    pub fn counts(&self) -> Counts {
        let mut counts = Counts::default();
        let mut folders = folder_counts::FolderCounts::new(&self.folders);
        let mut tags: HashMap<&str, (usize, usize)> = HashMap::new();
        let since = now().saturating_sub(7 * DAY);
        for a in &self.assets {
            if a.removed != 0 {
                counts.trash += 1;
                continue;
            }
            counts.all += 1;
            counts.favorite += usize::from(a.entry.favorite);
            counts.recent += usize::from(a.created >= since);
            counts.untagged += usize::from(a.tags.is_empty());
            counts.unfiled += usize::from(a.folders.is_empty());
            for tag in &a.tags {
                // The one-based live row number lets us count each spelling
                // once per asset without allocating a set for every row.
                let (count, last) = tags.entry(tag).or_default();
                if *last != counts.all {
                    *last = counts.all;
                    *count += 1;
                }
            }
            folders.add(&a.folders, counts.all);
        }
        counts.tags = tags
            .into_iter()
            .map(|(k, (count, _))| (k.to_owned(), count))
            .collect();
        counts.folders = folders.finish();
        counts
    }

    fn name_order(&self, a: usize, b: usize, rank: Ordering, descending: bool) -> Ordering {
        (if descending { rank.reverse() } else { rank })
            .then_with(|| self.assets[b].created.cmp(&self.assets[a].created))
            .then_with(|| a.cmp(&b))
    }

    fn sort_names(&self, ids: &mut [usize], descending: bool) {
        if ids.len() < 2 {
            return;
        }
        let order = |a, b, rank| self.name_order(a, b, rank, descending);
        let fallback = |list: &mut [usize]| {
            list.sort_unstable_by(|&a, &b| {
                order(a, b, compare_names(self.text.name(a), self.text.name(b)))
            })
        };

        // Bound both temporary allocations together, even for long imported
        // titles. The comparison fallback needs no key storage.
        const BUDGET: usize = 8 * 1024 * 1024;
        type Position = (usize, std::ops::Range<usize>);
        let positions = ids.len().saturating_mul(size_of::<Position>());
        if positions >= BUDGET {
            return fallback(ids);
        }
        let limit = (BUDGET - positions).min(ids.len() * 64);
        let mut keys = Vec::with_capacity(limit);
        let mut rows = Vec::with_capacity(ids.len());
        for &i in ids.iter() {
            let title = self.text.name(i);
            // Worst case: one marker, a four-byte length and one digit.
            if title.len().saturating_mul(6) > limit - keys.len() {
                return fallback(ids);
            }
            let start = keys.len();
            natural_key(title, &mut keys);
            rows.push((i, start..keys.len()));
        }
        rows.sort_unstable_by(|(a, x), (b, y)| {
            order(*a, *b, keys[x.clone()].cmp(&keys[y.clone()]))
        });
        for (dst, (i, _)) in ids.iter_mut().zip(rows) {
            *dst = i;
        }
    }

    fn nearest(
        &self,
        ids: impl Iterator<Item = usize>,
        seed: &Asset,
        tie: impl Fn(usize, usize) -> Ordering,
    ) -> Vec<usize> {
        const KEEP: usize = 100;
        const BATCH: usize = KEEP * 4;
        let hash = |a: &Asset| u64::from_str_radix(&a.fingerprint, 16).unwrap_or(0);
        let color = |a: &Asset| a.colors.first().map(|v| v.lab());
        let seed_hash = hash(seed);
        let seed_color = color(seed);
        type Row = (u32, usize);
        let compare = |a: &Row, b: &Row| a.0.cmp(&b.0).then_with(|| tie(a.1, b.1));
        let mut best = Vec::with_capacity(BATCH);
        let mut cutoff = None;
        for i in ids {
            let a = &self.assets[i];
            let bits = (seed_hash ^ hash(a)).count_ones() as f32;
            // Color distance can only increase this score. A tie at the
            // threshold can still win on the active sort and catalog order.
            if cutoff.is_some_and(|(score, _)| bits.to_bits() > score) {
                continue;
            }
            let d = seed_color
                .and_then(|s| color(a).map(|p| distance(s, p).sqrt()))
                .unwrap_or(20.0);
            let row = ((bits + d * 0.4).to_bits(), i);
            if cutoff
                .as_ref()
                .is_some_and(|last| !compare(&row, last).is_lt())
                || a.id == seed.id
            {
                continue;
            }
            best.push(row);
            if best.len() == BATCH {
                let (_, last, _) = best.select_nth_unstable_by(KEEP - 1, compare);
                cutoff = Some(*last);
                best.truncate(KEEP);
            }
        }
        best.sort_unstable_by(compare);
        best.into_iter().take(KEEP).map(|(_, i)| i).collect()
    }

    pub fn query(&self, q: &Query) -> Vec<usize> {
        let since = now().saturating_sub(7 * DAY);
        let current = Test::new(q, &self.folders, None, since);
        let smart = if q.smart.is_empty() {
            None
        } else {
            let Some(folder) = self.smart.iter().find(|f| f.id == q.smart) else {
                return vec![];
            };
            let Ok(filters) = Filters::deserialize(&folder.filters) else {
                return vec![];
            };
            Some((filters.as_query(), filters))
        };
        let extra = smart
            .as_ref()
            .map(|(q, f)| Test::new(q, &self.folders, Some(f), since));
        let trash = q.trash || extra.as_ref().is_some_and(|test| test.q.trash);
        let matches = self.assets.iter().enumerate().filter_map(|(i, a)| {
            ((a.removed != 0) == trash
                && current.matches(a, &self.text, i)
                && extra.as_ref().is_none_or(|f| f.matches(a, &self.text, i)))
            .then_some(i)
        });
        let similar = if !q.similar.is_empty() {
            q.similar.as_str()
        } else {
            extra.as_ref().map_or("", |test| test.q.similar.as_str())
        };
        let key = |i: usize| {
            let a = &self.assets[i];
            let v = match q.sort {
                Sort::Created if trash => a.removed,
                Sort::Created => a.created,
                Sort::Modified => a.modified,
                Sort::Size => a.size,
                Sort::Rating => u64::from(a.rating),
                Sort::Area => u64::from(a.entry.width) * u64::from(a.entry.height),
                Sort::Name => unreachable!(),
            };
            (if q.descending { !v } else { v }, !a.created)
        };
        if !similar.is_empty()
            && let Some(seed) = self.assets.iter().find(|a| a.id == similar)
        {
            return self.nearest(matches, seed, |a, b| {
                if q.sort == Sort::Name {
                    let rank = compare_names(self.text.name(a), self.text.name(b));
                    self.name_order(a, b, rank, q.descending)
                } else {
                    key(a).cmp(&key(b)).then_with(|| a.cmp(&b))
                }
            });
        }
        let mut ids: Vec<_> = matches.collect();
        if q.sort == Sort::Name {
            self.sort_names(&mut ids, q.descending);
        } else {
            sort_metadata(&mut ids, key);
        }
        ids
    }
}

fn sort_metadata(ids: &mut [usize], key: impl Fn(usize) -> (u64, u64)) {
    // Keep small results cheap and bound temporary keys to the catalog limit
    // (24 bytes per match including its original position on 64-bit targets).
    if !(1_024..=crate::model::MAX_ITEMS).contains(&ids.len()) {
        ids.sort_by_key(|&i| key(i));
        return;
    }

    // Opening a library normally visits assets in import order. Skip allocation
    // in either direction, but never reverse runs of equal timestamps.
    let keys = ids.iter().map(|&i| key(i));
    if keys.clone().is_sorted() {
        return;
    }
    if keys.is_sorted_by(|a, b| a > b) {
        ids.reverse();
    } else {
        ids.sort_by_cached_key(|&i| key(i));
    }
}

// Encode each number once, with the significant digit count in front.
// Lexicographic comparisons then sort arbitrary length numbers naturally.
fn natural_key(input: &str, output: &mut Vec<u8>) {
    let mut bytes = input.as_bytes();
    while let Some(&first) = bytes.first() {
        if first.is_ascii_digit() {
            let len = bytes.iter().take_while(|v| v.is_ascii_digit()).count();
            let (digits, tail) = bytes.split_at(len);
            let zeros = digits.iter().take_while(|&&v| v == b'0').count();
            let digits = &digits[zeros..];
            output.push(b'0');
            output.extend_from_slice(&(digits.len() as u32).to_be_bytes());
            output.extend_from_slice(digits);
            bytes = tail;
        } else {
            output.push(first);
            bytes = &bytes[1..];
        }
    }
}

fn compare_names(left: &str, right: &str) -> std::cmp::Ordering {
    fn numeric(bytes: &[u8]) -> (&[u8], &[u8]) {
        let n = bytes.iter().take_while(|c| c.is_ascii_digit()).count();
        let (digits, tail) = bytes.split_at(n);
        let leading = digits.iter().take_while(|&&c| c == b'0').count();
        (&digits[leading..], tail)
    }
    let (mut a, mut b) = (left.as_bytes(), right.as_bytes());
    while !a.is_empty() && !b.is_empty() {
        if a[0].is_ascii_digit() && b[0].is_ascii_digit() {
            let (x, tail_a) = numeric(a);
            let (y, tail_b) = numeric(b);
            let order = x.len().cmp(&y.len()).then_with(|| x.cmp(y));
            if !order.is_eq() {
                return order;
            }
            a = tail_a;
            b = tail_b;
        } else {
            if a[0] != b[0] {
                return a[0].cmp(&b[0]);
            }
            a = &a[1..];
            b = &b[1..];
        }
    }
    a.len().cmp(&b.len())
}

type RuleTest<'a> = Box<dyn Fn(&Asset) -> bool + 'a>;
impl Rule {
    fn valid(&self) -> bool {
        let field = self.field.as_str();
        let op = self.op.as_str();
        let text = self.value.trim();
        if self.value.encode_utf16().take(1025).count() > 1024
            || (text.is_empty() && !matches!(op, "present" | "empty"))
        {
            return false;
        }
        let number = || {
            text.parse::<f64>()
                .ok()
                .filter(|n| n.is_finite() && *n >= 0.0)
        };
        match field {
            "created" | "modified" => match op {
                "within" => text.parse::<u32>().is_ok_and(|n| (1..=36500).contains(&n)),
                "on" | "before" | "after" => {
                    text.len() == 10 && text.parse::<jiff::civil::Date>().is_ok()
                }
                _ => false,
            },
            "size" | "duration" | "rating" | "width" | "height" => {
                matches!(op, "min" | "max" | "exact")
                    && number().is_some_and(|n| field != "rating" || (n <= 5.0 && n.fract() == 0.0))
            }
            "tags" | "marks" => {
                matches!(op, "includes" | "excludes" | "exact" | "present" | "empty")
            }
            "name" | "note" | "source" | "ext" => matches!(
                op,
                "includes" | "excludes" | "exact" | "present" | "empty" | "begins" | "ends"
            ),
            _ => false,
        }
    }
    // Resolve dates and units once per query. A live smart folder can
    // contain twenty conditions over a six-figure catalog.
    fn compile(&self, now: u64) -> RuleTest<'_> {
        let op = self.op.as_str();
        let field = self.field.as_str();
        let value = self.value.trim();
        if matches!(field, "created" | "modified") {
            let interval = if op == "within" {
                let days = value.parse::<u64>().unwrap_or(0);
                now.saturating_sub(days.saturating_mul(DAY))..now.saturating_add(1)
            } else {
                let Ok(day) = value.parse::<jiff::civil::Date>() else {
                    return Box::new(|_| false);
                };
                let zone = jiff::tz::TimeZone::system();
                let midnight = |d: jiff::civil::Date| {
                    d.at(0, 0, 0, 0)
                        .to_zoned(zone.clone())
                        .ok()
                        .map(|v| v.timestamp().as_millisecond().max(0) as u64)
                };
                let Some(start) = midnight(day) else {
                    return Box::new(|_| false);
                };
                match op {
                    "before" => 0..start,
                    "after" => start..u64::MAX,
                    _ => start..day.tomorrow().ok().and_then(midnight).unwrap_or(u64::MAX),
                }
            };
            return Box::new(move |a| {
                interval.contains(if field == "created" {
                    &a.created
                } else {
                    &a.modified
                })
            });
        }
        if matches!(field, "size" | "width" | "height" | "rating" | "duration") {
            let target = value.parse::<f64>().unwrap_or(f64::NAN)
                * if field == "size" { 1_048_576.0 } else { 1.0 };
            return Box::new(move |a| {
                let n = match field {
                    "size" => a.size as f64,
                    "width" => a.entry.width as f64,
                    "height" => a.entry.height as f64,
                    "rating" => a.rating as f64,
                    _ if a.duration == 0.0 => return false,
                    _ => a.duration,
                };
                match op {
                    "min" => n >= target,
                    "max" => n <= target,
                    _ => n == target,
                }
            });
        }
        let want = normalize(value);
        let matches = move |input: &str| {
            if matches!(op, "present" | "empty") {
                return !input.is_empty();
            }
            let text = ComposingNormalizer::new_nfkc()
                .normalize(input)
                .to_lowercase();
            match op {
                "begins" => text.starts_with(&want),
                "ends" => text.ends_with(&want),
                "exact" => text == want,
                _ => text.contains(&want),
            }
        };
        Box::new(move |a| {
            let found = match field {
                "name" => matches(&a.entry.title),
                "source" => matches(&a.source),
                "ext" => matches(&a.ext),
                "note" => matches(&a.note),
                "tags" if matches!(op, "present" | "empty") => !a.tags.is_empty(),
                "tags" => a.tags.iter().any(|t| matches(t)),
                "marks" => a
                    .marks
                    .iter()
                    .any(|m| m["text"].as_str().is_some_and(&matches)),
                _ => false,
            };
            found != matches!(op, "empty" | "excludes")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::organizer::Edit;
    use image::{Rgba, RgbaImage};
    use std::{fs, path::PathBuf, sync::atomic::AtomicBool};
    use uuid::Uuid;

    pub(super) struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub(super) fn image_library() -> (Temp, Library) {
        let temp = Temp(std::env::temp_dir().join(format!("qitu-query-{}", Uuid::new_v4())));
        fs::create_dir(&temp.0).unwrap();
        let mut library = Library::open_or_create(&temp.0).unwrap();
        let mut paths = Vec::new();
        for (w, h) in [(10, 10), (10, 18), (19, 10), (20, 10)] {
            let path = temp.0.join(format!("风景-{w}x{h}.png"));
            RgbaImage::from_pixel(w, h, Rgba([123, 45, 67, 255]))
                .save(&path)
                .unwrap();
            paths.push(path);
        }
        library
            .import(&paths, &AtomicBool::new(false), |_, _| {})
            .unwrap();
        (temp, library)
    }

    #[test]
    fn smart_name_follows_edits_undo_and_reopen_without_matching_notes() {
        let (_temp, mut library) = image_library();
        library
            .apply(&[0], Edit::Rename("Cafe\u{301} 2".into()))
            .unwrap();
        library
            .apply(&[1], Edit::Rename("Ｃａｆé ２".into()))
            .unwrap();
        library
            .apply(&[2], Edit::Note("café 2.png".into()))
            .unwrap();
        let mut filters = Query::default().filters();
        filters["field"] = json!("name");
        filters["text"] = json!("\"café 2.png\"");
        let query = Query {
            smart: library.save_smart("同名图片", filters).unwrap(),
            sort: Sort::Name,
            ..Default::default()
        };
        let all = Query {
            sort: Sort::Name,
            ..Default::default()
        };
        let expected: Vec<_> = library.query(&all).into_iter().filter(|&i| i < 2).collect();
        assert_eq!(library.query(&query), expected);
        library
            .apply(&[0], Edit::Rename("其他图片".into()))
            .unwrap();
        assert_eq!(library.query(&query), [1]);
        library.undo().unwrap();
        assert_eq!(library.query(&query), expected);
        assert_eq!(
            Library::reopen(&library.root).unwrap().query(&query),
            expected
        );
    }

    #[test]
    fn tag_state_intersects_folder_subtree_search_and_favorites_and_survives_reopen() {
        let (_temp, mut library) = image_library();
        let parent = library.create_folder("画册", "").unwrap();
        let child = library.create_folder("内页", &parent).unwrap();
        let ordered = Query {
            sort: Sort::Name,
            descending: false,
            ..Default::default()
        };
        let [a, b, c, outside]: [usize; 4] = library.query(&ordered).try_into().unwrap();
        library
            .apply(&[a], Edit::AddFolder(parent.clone()))
            .unwrap();
        library
            .apply(&[b, c], Edit::AddFolder(child.clone()))
            .unwrap();
        library
            .apply(&[b], Edit::Tags(vec!["夏天".into()]))
            .unwrap();
        library.apply(&[b, c], Edit::Favorite(true)).unwrap();
        let scope = Query {
            folder: parent,
            text: "风景".into(),
            ..ordered.clone()
        };
        for (present, op, expected) in [(false, "empty", vec![a, c]), (true, "present", vec![b])] {
            let q = Query {
                has_tags: Some(present),
                ..scope.clone()
            };
            assert!(q.has_media_filters());
            assert_eq!(library.query(&q), expected);
            let filters = library.filters_for_save(&q).unwrap();
            assert_eq!(filters["scope"], "folder");
            assert_eq!(
                filters["rules"],
                json!([{"field":"tags","op":op,"value":""}])
            );
            let smart = library.save_smart(op, filters).unwrap();
            let saved = Query {
                smart,
                ..ordered.clone()
            };
            let reopened = Library::reopen(&library.root).unwrap();
            assert_eq!(reopened.query(&saved), expected);
            assert_eq!(reopened.fixed_tag_state(&saved), Some(present));

            let clean = q.without_media_filters();
            assert!(!clean.has_media_filters());
            assert_eq!(clean.text, scope.text);
            assert_eq!(clean.folder, scope.folder);
            assert_eq!((clean.sort, clean.descending), (Sort::Name, false));
            assert_eq!(library.query(&clean), [a, b, c]);
            assert_eq!(library.query(&q), expected);
            let favorites = Query {
                favorite: true,
                has_tags: Some(present),
                ..ordered.clone()
            };
            assert_eq!(library.query(&favorites), [if present { b } else { c }]);
        }
        let none = Query {
            folder: child,
            text: "10x".into(),
            has_tags: Some(false),
            ..ordered.clone()
        };
        assert!(library.query(&none).is_empty());
        assert_eq!(library.query(&none.without_media_filters()), [b]);

        let global = Query {
            untagged: true,
            ..ordered.clone()
        };
        assert_eq!(library.fixed_tag_state(&global), Some(false));
        assert!(!global.has_media_filters());
        assert_eq!(
            library.query(&global.without_media_filters()),
            [a, c, outside]
        );
        let tagged = Query {
            tags: vec!["夏天".into()],
            ..ordered
        };
        assert_eq!(library.fixed_tag_state(&tagged), Some(true));
        assert_eq!(library.query(&tagged.without_media_filters()), [b]);
    }

    #[test]
    fn tag_changes_invalidate_both_presence_filters() {
        let (_temp, mut library) = image_library();
        let mut counts = Some(library.counts());
        let tags = vec!["新标签".to_owned()];
        for (present, edit) in [
            (false, Edit::AddTags(tags.clone())),
            (true, Edit::RemoveTags(tags)),
        ] {
            let q = Query {
                has_tags: Some(present),
                ..Default::default()
            };
            assert!(library.query(&q).contains(&0));
            assert!(
                !library
                    .apply_and_refresh(&[0], edit, &q, &mut counts)
                    .unwrap()
            );
            assert!(!library.query(&q).contains(&0));
            assert_eq!(counts, Some(library.counts()));
        }
    }

    #[test]
    fn refining_smart_folders_preserves_custom_fields_and_rejects_lossy_combinations() {
        let (_temp, mut library) = image_library();
        let folder = library.create_folder("画册", "").unwrap();
        let child = library.create_folder("内页", &folder).unwrap();
        library
            .apply(&[0], Edit::AddFolder(folder.clone()))
            .unwrap();
        library.apply(&[1], Edit::AddFolder(child)).unwrap();
        let mut base = Query {
            folder,
            ..Default::default()
        }
        .filters();
        base["direct"] = json!(true);
        base["rules"] = json!([
            {"field":"width","op":"min","value":"10","custom":1},
            {"field":"name","op":"includes","value":"风景"}
        ]);
        base["custom"] = json!({"nested":true});
        let smart = library.save_smart("原条件", base.clone()).unwrap();
        let q = Query {
            smart,
            has_tags: Some(false),
            text: "风景".into(),
            ..Default::default()
        };
        let filters = library.filters_for_save(&q).unwrap();
        assert_eq!(filters["custom"], base["custom"]);
        assert_eq!(filters["rules"][0], base["rules"][0]);
        assert_eq!(filters["rules"][1], base["rules"][1]);
        assert_eq!(filters["rules"][2], tag_rule(false));
        assert_eq!(library.query(&q), [0]);
        let smart = library.save_smart("细分结果", filters).unwrap();
        let saved = Query {
            smart,
            ..Default::default()
        };
        assert_eq!(Library::reopen(&library.root).unwrap().query(&saved), [0]);
        assert_eq!(library.smart[0].filters, base);

        library.smart[0].filters["match"] = json!("any");
        assert!(library.filters_for_save(&q).is_err());
        assert_eq!(library.fixed_tag_state(&q), None);
        library.smart[0].filters["rules"] = json!([tag_rule(true),
            {"field":"tags","op":"includes","value":"夏天"}]);
        assert_eq!(library.fixed_tag_state(&q), Some(true));
        library.smart[0].filters["rules"] = json!([base["rules"][0]]);
        assert_eq!(library.filters_for_save(&q).unwrap()["match"], "all");
        library.smart[0].filters["match"] = json!("all");
        library.smart[0].filters["rules"] = json!(vec![base["rules"][0].clone(); 20]);
        assert!(library.filters_for_save(&q).is_err());
        library.smart[0].filters = base;
        library.smart[0].filters["text"] = json!("河流");
        assert!(library.filters_for_save(&q).is_err());
    }

    #[test]
    fn orientation_filters_combine_with_metadata_and_reopen_in_v1_libraries() {
        let (_temp, mut library) = image_library();
        let ids = [0, 1, 2, 3];
        let folder = library.create_folder("画册", "").unwrap();
        library
            .apply(&ids, Edit::AddFolder(folder.clone()))
            .unwrap();
        library
            .apply(&ids, Edit::Tags(vec!["夏天".into()]))
            .unwrap();
        library.apply(&ids, Edit::Rating(4)).unwrap();
        let query = Query {
            folder,
            tags: vec!["夏天".into()],
            rating: 4,
            text: "风景".into(),
            color: "#7b2d43".into(),
            tolerance: 0.05,
            ext: "png".into(),
            shape: "wide".into(),
            sort: Sort::Name,
            descending: false,
            ..Default::default()
        };
        for (shape, sizes) in [
            ("portrait", vec![(10, 18)]),
            ("square", vec![(10, 10)]),
            ("landscape", vec![(19, 10), (20, 10)]),
            ("wide", vec![(20, 10)]),
        ] {
            let live = Query {
                shape: shape.into(),
                ..query.clone()
            };
            let rows = library.query(&live);
            assert_eq!(
                rows.iter()
                    .map(|&id| {
                        let a = &library.assets[id].entry;
                        (a.width, a.height)
                    })
                    .collect::<Vec<_>>(),
                sizes
            );
            assert_eq!(live.filters()["shape"], shape);
            let smart = library.save_smart(shape, live.filters()).unwrap();
            let saved = Query {
                smart,
                sort: Sort::Name,
                descending: false,
                ..Default::default()
            };
            assert_eq!(Library::reopen(&library.root).unwrap().query(&saved), rows);
        }
        for miss in [
            Query {
                rating: 5,
                ..query.clone()
            },
            Query {
                tags: vec!["冬天".into()],
                ..query.clone()
            },
            Query {
                text: "春天".into(),
                ..query.clone()
            },
            Query {
                ext: "jpg".into(),
                ..query.clone()
            },
            Query {
                color: "#ffffff".into(),
                ..query.clone()
            },
        ] {
            assert!(library.query(&miss).is_empty());
        }
        let clean = query.without_media_filters();
        assert!(!clean.has_media_filters());
        assert_eq!(clean.text, query.text);
        assert_eq!(clean.folder, query.folder);
        assert_eq!(clean.tags, query.tags);
        assert_eq!((clean.sort, clean.descending), (Sort::Name, false));
        assert_eq!(library.query(&clean).len(), 4);
        assert_eq!(library.query(&query).len(), 1);
        // Older v1 smart folders had no optional rule fields, and an empty
        // shape. An omitted shape likewise places no restriction on size.
        let mut legacy = json!({
            "scope":"all", "folder":"", "text":"风景", "tags":[], "ext":"", "shape":"",
            "rating":0, "minWidth":0, "minHeight":0, "color":"", "tolerance":18, "similar":""
        });
        assert!(valid_filters(&legacy));
        let old = library.save_smart("旧版", legacy.clone()).unwrap();
        legacy.as_object_mut().unwrap().remove("shape");
        assert!(valid_filters(&legacy));
        let no_shape = library.save_smart("未设置方向", legacy).unwrap();
        let library = Library::reopen(&library.root).unwrap();
        for smart in [old, no_shape] {
            let q = Query {
                smart,
                ..Default::default()
            };
            assert_eq!(library.query(&q).len(), 4);
            assert_eq!(
                library
                    .query(&Query {
                        shape: "wide".into(),
                        ..q
                    })
                    .len(),
                1
            );
        }
    }
}
