mod components;
mod constants;
mod pages;
mod routes;
mod utils;

use yew::prelude::*;
use yew_router::prelude::*;

use routes::{switch, Route};

#[function_component(App)]
fn app() -> Html {
    html! {
        <BrowserRouter>
            <div class="app">
                <Switch<Route> render={switch} />
            </div>
        </BrowserRouter>
    }
}

fn main() {
    yew::Renderer::<App>::new().render();
}
