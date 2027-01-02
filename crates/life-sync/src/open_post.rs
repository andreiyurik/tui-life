use crate::error::{Error, Result};
use crate::post::{Home, Post, Reach};
use tokio::runtime::{Builder, Runtime};

pub struct OpenPost {
    runtime: Runtime,
    post: Post,
}

impl OpenPost {
    pub fn open(home: Home, reach: Reach) -> Result<Self> {
        let runtime = Builder::new_multi_thread().worker_threads(2).enable_all().build();
        let runtime = runtime.map_err(Error::broken)?;
        let post = runtime.block_on(Post::open(home, reach))?;
        Ok(Self { runtime, post })
    }

    pub fn wait_for<Told>(&self, talk: impl AsyncFnOnce(&Post) -> Result<Told>) -> Result<Told> {
        self.runtime.block_on(talk(&self.post))
    }
}

impl Drop for OpenPost {
    fn drop(&mut self) {
        self.runtime.block_on(self.post.close());
    }
}
