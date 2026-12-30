//! CatPaw web platform: the DOM and Web APIs, implemented in plain Rust.
//!
//! This crate knows nothing about any JavaScript engine. It implements the
//! traits `cargo xtask bindgen` generates from Web IDL ([`generated`]) on the
//! unit type [`Web`], working on a page's DOM arena and its platform objects
//! ([`PageState`]), and reaches script only through `catpaw_js::ScriptHost`
//! ([`Cx::script`]). An engine backend (`catpaw-bindings-boa`) supplies that
//! host and the glue that calls into these traits.
//!
//! Besides the APIs themselves, the crate owns the page's event loop
//! ([`event_loop`]), event dispatch ([`events`]) and the HTML parser's
//! interleaving with script execution ([`scripting`]).

mod abort;
pub mod activation;
pub mod agent;
mod attributes;
mod autofocus;
mod beacon;
pub mod canvas;
pub mod channels;
pub mod clock;
mod collections;
mod console;
pub mod cookie_store;
pub mod cookie_time;
mod cors;
pub mod crypto;
mod css_events;
pub mod cssom;
pub mod custom_elements;
mod dnd;
pub mod raster_images;
pub use dnd::change_transfer_files;
mod document;
pub mod element;
mod encoding;
pub mod event_loop;
pub mod events;
mod faces;
pub mod idle;
pub use faces::capture_control_face;
mod fetch;
mod file_api;
pub mod internals;
pub mod overlays;
pub use file_api::{cloned_file_list, message_blob_bytes, read_sync, snapshot_files};
pub mod font_source;
mod fonts;
pub use fonts::capture_loaded_fonts;
mod forms;
mod fragment;
pub mod frames;
pub mod generated;
pub mod history;
pub mod html_names;
mod http_cache;
mod hyperlink;
mod implementation;
mod integrity;
pub use implementation::parser_for_document;
pub mod input;
pub mod intersection_observer;
mod layout;
pub use layout::{caret_position, control_caret_rect, scope_hits, svg_bounds};
pub mod view_transitions;
mod visibility;
pub use layout::{capture_viewport, embedded_viewport, screenshot};
mod media;
mod media_decode;
pub mod media_elements;
pub mod mime;
pub mod mixed_content;
mod mutation_observer;
pub mod navigation_timing;
pub mod net;
mod node;
pub mod page;
mod performance;
pub mod permissions;
pub mod profile;
pub mod promises;
mod range;
pub use range::{Highlight, highlight_hit, update_highlights};
pub mod csp;
pub mod indexed_db;
mod referrer;
pub mod reflect;
mod refresh;
mod resize_observer;
pub mod script_url;
pub mod scripting;
mod selection;
pub mod settle;
mod shadow;
mod storage;
mod streams;
mod style;
pub mod web_locks;
pub use style::{declaration_parent, rule_style};
mod stylesheets;
mod svg;
pub mod svg_motion;
pub mod svg_raster;
mod traversal;
mod ui_events;
pub use ui_events::initialize_ui;
mod responsive;
pub use responsive::{corrected_size, image_source};
mod url_api;
pub use url_api::origin_keys;
pub mod validation;
mod webcrypto;
mod websocket;
mod window;
pub mod workers;
pub use window::named_window_property;
mod xhr;
pub use xhr::{response_document, response_generation};
mod xpath;

pub use attributes::{clone_attribute, equal_attributes};
pub use collections::{
    AllResult, all_element_keys, all_elements, all_named, cached_list_entry, options_owner,
    table_collection,
};
pub use collections::{fieldset_elements, fieldset_form, static_node_list};
pub use document::{create_cdata_section, known_unnamed_document};
pub use element::{TokenListObject, interface_for_node};
pub use fetch::{clone_with_tee, existing_body_stream, set_body_stream};
pub use forms::{form_indexed, form_named, form_names, initialize_option, set_option_at};
pub use generated::InterfaceId;
pub use layout::{capture_scroll_offsets, check_visibility, scroll_state, visibility_with_auto};
pub use node::{move_before, nodes_equal};
pub use page::{
    ConsoleLevel, ConsoleMessage, Cx, DialogAnswer, DialogPolicy, DialogRecord, NativeMicrotask,
    NavigationRequest, PageConfig, PageState, PlatformObject,
};
pub use referrer::NavigationReferrer;
pub use selection::text_selection_changed;
pub use stylesheets::highlights::text_highlights;
pub use stylesheets::{
    add_effect, animation_info, apply_shadow_sheets, capture_animations,
    computed_value as computed_property, control_animation, copy_registrations, decode_css,
    inspector_media_matches, inspector_stylesheets, register_property,
};

/// The type every generated `XImpl` trait is implemented on.
pub struct Web;
