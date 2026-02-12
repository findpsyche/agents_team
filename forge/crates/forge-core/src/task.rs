use serde::{Deserialize, Serialize};
use uuid::Uuid;
use std::collections::{HashMap, HashSet};
use crate::error::ForgeError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Complexity {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskStatus {
    Pending,
    Running,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: Uuid,
    pub title: String,
    pub description: String,
    pub depends_on: Vec<Uuid>,
    pub complexity: Complexity,
    pub context_sections: Vec<String>,
    pub output_section: String,
    pub status: TaskStatus,
    pub output: Option<String>,
}

impl Task {
    pub fn new(title: impl Into<String>, description: impl Into<String>, complexity: Complexity) -> Self {
        Self {
            id: Uuid::new_v4(),
            title: title.into(),
            description: description.into(),
            depends_on: Vec::new(),
            complexity,
            context_sections: Vec::new(),
            output_section: String::new(),
            status: TaskStatus::Pending,
            output: None,
        }
    }
}

#[derive(Debug, Default)]
pub struct TaskGraph {
    tasks: HashMap<Uuid, Task>,
}

impl TaskGraph {
    pub fn new() -> Self {
        Self { tasks: HashMap::new() }
    }

    pub fn add_task(&mut self, task: Task) {
        self.tasks.insert(task.id, task);
    }

    pub fn get_task(&self, id: &Uuid) -> Option<&Task> {
        self.tasks.get(id)
    }

    pub fn get_task_mut(&mut self, id: &Uuid) -> Option<&mut Task> {
        self.tasks.get_mut(id)
    }

    pub fn ready_tasks(&self) -> Vec<&Task> {
        self.tasks.values().filter(|t| {
            t.status == TaskStatus::Pending
                && t.depends_on.iter().all(|dep_id| {
                    self.tasks.get(dep_id)
                        .map(|d| d.status == TaskStatus::Completed)
                        .unwrap_or(true)
                })
        }).collect()
    }

    pub fn all_completed(&self) -> bool {
        self.tasks.values().all(|t| t.status == TaskStatus::Completed)
    }

    pub fn mark_completed(&mut self, id: &Uuid, output: String) {
        if let Some(task) = self.tasks.get_mut(id) {
            task.status = TaskStatus::Completed;
            task.output = Some(output);
        }
    }

    pub fn mark_failed(&mut self, id: &Uuid) {
        if let Some(task) = self.tasks.get_mut(id) {
            task.status = TaskStatus::Failed;
        }
    }

    pub fn mark_running(&mut self, id: &Uuid) {
        if let Some(task) = self.tasks.get_mut(id) {
            task.status = TaskStatus::Running;
        }
    }

    pub fn tasks(&self) -> impl Iterator<Item = &Task> {
        self.tasks.values()
    }

    pub fn validate(&self) -> Result<(), ForgeError> {
        // Check for missing dependencies
        for task in self.tasks.values() {
            for dep_id in &task.depends_on {
                if !self.tasks.contains_key(dep_id) {
                    return Err(ForgeError::Task(format!(
                        "Task '{}' depends on unknown task {}", task.title, dep_id
                    )));
                }
            }
        }
        // Check for cycles using DFS
        let mut visited = HashSet::new();
        let mut in_stack = HashSet::new();
        for id in self.tasks.keys() {
            if self.has_cycle(*id, &mut visited, &mut in_stack) {
                return Err(ForgeError::Task("Cycle detected in task graph".into()));
            }
        }
        Ok(())
    }

    fn has_cycle(&self, id: Uuid, visited: &mut HashSet<Uuid>, in_stack: &mut HashSet<Uuid>) -> bool {
        if in_stack.contains(&id) { return true; }
        if visited.contains(&id) { return false; }
        visited.insert(id);
        in_stack.insert(id);
        if let Some(task) = self.tasks.get(&id) {
            for dep in &task.depends_on {
                if self.has_cycle(*dep, visited, in_stack) {
                    return true;
                }
            }
        }
        in_stack.remove(&id);
        false
    }
}
