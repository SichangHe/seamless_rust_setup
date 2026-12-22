"""Box each warp route of `mdbook_incremental_preview` behind one response type.

Usage: box_routes.py WEB_SERVER_RS   (edits in place; meant for a private copy)
"""

import sys
from pathlib import Path

OLD = """    let routes = search
        .or(live_patch)
        .or(build_artifact)
        .or(live_patch_script_filter())
        // Fall back to the source directory for assets.
        .or(no_copy_files_except_ext)
        .or(fallback_route);
"""
NEW = """    let routes = boxed(search)
        .or(boxed(live_patch)).unify().boxed()
        .or(boxed(build_artifact)).unify().boxed()
        .or(boxed(live_patch_script_filter())).unify().boxed()
        // Fall back to the source directory for assets.
        .or(boxed(no_copy_files_except_ext)).unify().boxed()
        .or(boxed(fallback_route)).unify().boxed();
"""
HELPER = """
/// Erase a route's type so that later routes do not compile copies of it.
fn boxed<R: warp::Reply + 'static>(
    route: impl Filter<Extract = (R,), Error = warp::Rejection> + Clone + Send + Sync + 'static,
) -> warp::filters::BoxedFilter<(warp::reply::Response,)> {
    route.map(warp::Reply::into_response).boxed()
}
"""
path = Path(sys.argv[1])
source = path.read_text()
assert source.count(OLD) == 1
path.write_text(source.replace(OLD, NEW) + HELPER)
