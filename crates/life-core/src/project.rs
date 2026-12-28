use crate::event::{Change, Value};
use crate::fields;
use crate::store::{Record, Store};
use crate::tasks::{List, Tasks};
use serde::Serialize;

pub const ATTACHMENT: &str = "attachment";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Attachment {
    #[serde(rename = "ref")]
    pub reference: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Project {
    pub list: String,
    pub title: String,
    pub open_tasks: usize,
    pub attachments: Vec<Attachment>,
}

impl Project {
    pub fn attached(&self, path: &str) -> Option<&Attachment> {
        self.attachments.iter().find(|attachment| attachment.path == path)
    }

    pub fn has_files(&self) -> bool {
        !self.attachments.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Projects {
    pub all: Vec<Project>,
}

fn text_of<'a>(record: &'a Record, field: &str) -> Option<&'a str> {
    record.fields.get(field).and_then(Value::as_str)
}

fn attachments_of<'a>(store: &'a Store, list: &'a str) -> impl Iterator<Item = &'a Record> {
    store.records(ATTACHMENT).filter(move |record| text_of(record, "list") == Some(list))
}

impl Projects {
    pub fn of(store: &Store, tasks: &Tasks) -> Self {
        let project = |list: &List| {
            let mut records: Vec<&Record> = attachments_of(store, &list.reference).collect();
            records.sort_by_key(|record| record.created.clone());
            let attachment = |record: &&Record| {
                let path = text_of(record, "path")?.to_owned();
                Some(Attachment { reference: record.reference.clone(), path })
            };
            Project {
                list: list.reference.clone(),
                title: list.title.clone(),
                open_tasks: list.open,
                attachments: records.iter().filter_map(attachment).collect(),
            }
        };
        let mut all: Vec<Project> = tasks.lists.iter().filter(|list| list.is_active()).map(project).collect();
        all.sort_by_key(|project| !project.has_files());
        Self { all }
    }

    pub fn get(&self, list: &str) -> Option<&Project> {
        self.all.iter().find(|project| project.list == list)
    }

    pub fn holding(&self, attachment: &str) -> Option<(&Project, &Attachment)> {
        self.all.iter().find_map(|project| {
            let held = project.attachments.iter().find(|held| held.reference == attachment)?;
            Some((project, held))
        })
    }
}

pub fn attach(list: &str, path: &str) -> Change {
    Change::set(ATTACHMENT, format!("{list}/{path}"), fields! { "list": list, "path": path })
}

pub fn detach(attachment: &str) -> Change {
    Change::drop(ATTACHMENT, attachment)
}

pub fn detach_all<'a>(store: &'a Store, list: &'a str) -> impl Iterator<Item = Change> + 'a {
    attachments_of(store, list).map(|record| detach(&record.reference))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Author;
    use crate::lists::drop_list;
    use crate::tasks::new_list;

    fn projects(store: &Store) -> Projects {
        Projects::of(store, &Tasks::of(store, &[]))
    }

    fn told(projects: &Projects) -> Vec<String> {
        let paths = |project: &Project| {
            let paths: Vec<&str> = project.attachments.iter().map(|held| held.path.as_str()).collect();
            format!("{}: {}", project.title, paths.join(" "))
        };
        projects.all.iter().map(paths).collect()
    }

    #[test]
    fn a_list_with_files_is_a_project_and_stands_first() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        store.commit(Author::Me, vec![new_list("Groceries", &[]), new_list("Blog", &[])]).unwrap();
        assert_eq!(told(&projects(&store)), ["Groceries: ", "Blog: "]);
        let changes = vec![attach("blog", "~/Blog"), attach("blog", "~/Photos/2026")];
        store.commit(Author::Me, changes).unwrap();
        assert_eq!(told(&projects(&store)), ["Blog: ~/Blog ~/Photos/2026", "Groceries: "]);
        store.commit(Author::Me, vec![attach("blog", "~/Blog")]).unwrap();
        assert_eq!(told(&projects(&store))[0], "Blog: ~/Blog ~/Photos/2026", "the same place is kept once");
        let (project, held) =
            projects(&store).holding("blog/~/Blog").map(|(a, b)| (a.clone(), b.clone())).unwrap();
        assert_eq!((project.title.as_str(), held.path.as_str()), ("Blog", "~/Blog"));
        store.commit(Author::Me, vec![detach("blog/~/Blog")]).unwrap();
        assert_eq!(told(&projects(&store))[0], "Blog: ~/Photos/2026");
    }

    #[test]
    fn two_computers_that_attach_the_same_folder_write_one_record() {
        assert_eq!(attach("blog", "~/Blog").reference().unwrap(), "blog/~/Blog");
        let fields = fields! { "list": "blog", "path": "~/Blog" };
        assert_eq!(crate::schema::fixed_reference(ATTACHMENT, &fields).unwrap(), "blog/~/Blog");
        assert!(crate::schema::problems(ATTACHMENT, &fields).is_empty());
        let loose = fields! { "list": "blog", "path": "Blog" };
        assert_eq!(crate::schema::problems(ATTACHMENT, &loose).len(), 1);
    }

    #[test]
    fn a_dropped_list_lets_its_files_go_and_undo_brings_them_back() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        store.commit(Author::Me, vec![new_list("Blog", &[]), attach("blog", "~/Blog")]).unwrap();
        store.commit(Author::Me, drop_list(&store, "blog")).unwrap();
        assert_eq!(store.records(ATTACHMENT).count(), 0);
        store.undo(Author::Me).unwrap();
        assert_eq!(told(&projects(&store)), ["Blog: ~/Blog"]);
    }
}
