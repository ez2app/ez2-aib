// on the main site, read only: the rows that would go, one line each (aib-cloud sitecopy::rows); every query in one order (ORDER BY), so the same rows give the same lines (aeb5c design r2 L1). Standard input: the list.
$list = json_decode( stream_get_contents( STDIN ), true ); if ( ! is_array( $list ) || "ez2-stage-copy-list-1" !== ( $list["format"] ?? "" ) ) { c_stop( "list_unread" ); }
c_db( true ); $p = $GLOBALS["c_p"]; $GLOBALS["c_n"] = array();
function c_line( $t, $row, $v = null ) { $GLOBALS["c_n"][ $t ] = ( $GLOBALS["c_n"][ $t ] ?? 0 ) + 1; $a = array( "t" => $t, "r" => array_map( function ( $x ) { return null === $x ? null : base64_encode( $x ); }, $row ) ); if ( null !== $v ) { $a["v"] = $v; } c_out( $a ); }
// a meta value as it goes, as a tree: opened when it opens, else its text
function c_tree( $v ) { $o = t_open( (string) $v, 0 ); return null === $o ? array( "s" => base64_encode( (string) $v ) ) : $o; }
// paths of a setting's fields: "*" any one name, "#" any number, "a.b" by name. Only what a path names is kept.
function c_keep( $v, $paths ) { if ( in_array( array(), $paths, true ) ) { if ( is_array( $v ) ) { return array() === $v ? $v : null; } return c_pack( $v ) ? null : $v; } if ( ! is_array( $v ) ) { return null; }
  $out = array(); foreach ( $v as $k => $w ) { $next = array(); foreach ( $paths as $q ) { if ( $q[0] === ( is_int( $k ) ? "#" : $k ) || ( "*" === $q[0] && ! is_int( $k ) ) ) { $next[] = array_slice( $q, 1 ); } }
    if ( ! $next ) { continue; } $x = is_array( $w ) && array() === $w ? $w : c_keep( $w, $next ); if ( null !== $x ) { $out[ $k ] = $x; } } return $out; }
// the value as it may go, or null: "plain" a text or number that is not a stored array; a list of paths for an array
function c_value( $v, $how ) { if ( null === $v ) { return null; } if ( "plain" === $how ) { return c_pack( $v ) ? null : $v; }
  if ( ! is_array( $how ) ) { c_stop( "list_way_unknown" ); } if ( "" === $v ) { return ""; } $u = c_open( $v, $ok ); if ( ! $ok || ! is_array( $u ) ) { return null; }
  return serialize( c_keep( $u, array_map( function ( $s ) { return explode( ".", $s ); }, $how ) ) ); }
$bare = array(); foreach ( c_tables() as $t ) { if ( 0 !== strpos( $t, $p ) ) { c_stop( "table_of_another_kind" ); } $bare[] = substr( $t, strlen( $p ) ); }
$base = array( "posts", "postmeta", "terms", "termmeta", "term_taxonomy", "term_relationships", "options" ); $known = array_merge( $base, array_keys( $list["tables"] ), $list["tables_shape_only"], $list["tables_left"] );
if ( array_diff( $bare, $known ) ) { c_stop( "table_not_on_list" ); } if ( array_diff( $base, $bare ) ) { c_stop( "tables_missing" ); }
$types = array_column( c_rows( "SELECT DISTINCT post_type AS t FROM {$p}posts ORDER BY 1" ), "t" ); if ( array_diff( $types, $list["post_types"], $list["post_types_left"] ) ) { c_stop( "post_type_not_on_list" ); }
// nothing of a person's may be there at all (afb95 COPY r1)
$zero = array( "people" => c_rows( "SELECT COUNT(*) AS n FROM {$p}users" )[0]["n"] );
foreach ( c_rows( "SELECT meta_value AS v FROM {$p}usermeta WHERE meta_key = " . c_s( $p . "capabilities" ) . " ORDER BY umeta_id" ) as $r ) { $zero["people"] -= array( "administrator" => true ) === c_open( $r["v"], $ok ) ? 1 : 0; }
$zero["comments"] = c_rows( "SELECT COUNT(*) AS n FROM {$p}comments WHERE comment_author_email <> 'wapuu@wordpress.example'" )[0]["n"];
$zero["orders"] = c_rows( "SELECT COUNT(*) AS n FROM {$p}posts WHERE post_type IN " . c_in( $list["order_types"] ) )[0]["n"];
foreach ( $list["tables_must_be_empty"] as $t ) { if ( in_array( $t, $bare, true ) ) { $zero[ $t ] = c_rows( "SELECT COUNT(*) AS n FROM `{$p}{$t}`" )[0]["n"]; } }
if ( array_filter( $zero ) ) { c_stop( "people_things" ); }
foreach ( array_merge( array_keys( $list["tables"] ), $list["tables_shape_only"] ) as $t ) { if ( in_array( $t, $bare, true ) ) { c_line( "shape", array( "name" => $t, "sql" => preg_replace( "~ AUTO_INCREMENT=\d+~", "", mysqli_fetch_row( c_q( "SHOW CREATE TABLE `{$p}{$t}`" ) )[1] ) ) ); } }
// published, without a password; files that belong to such a page or to none
$ids = array_column( c_rows( "SELECT ID FROM {$p}posts WHERE post_type IN " . c_in( array_diff( $list["post_types"], array( "attachment" ) ) ) . " AND post_status = 'publish' AND post_password = '' ORDER BY ID" ), "ID" );
$ids = array_merge( $ids, in_array( "attachment", $list["post_types"], true ) ? array_column( c_rows( "SELECT ID FROM {$p}posts WHERE post_type = 'attachment' AND post_status = 'inherit' AND post_password = '' AND ( post_parent = 0 OR post_parent IN " . c_ids( $ids ) . " ) ORDER BY ID" ), "ID" ) : array() );
$cols = "ID, post_date, post_date_gmt, post_content, post_title, post_excerpt, post_status, comment_status, ping_status, post_name, post_modified, post_modified_gmt, post_parent, guid, menu_order, post_type, post_mime_type";
foreach ( $ids as $i ) { $r = c_rows( "SELECT $cols FROM {$p}posts WHERE ID = " . (int) $i )[0]; if ( $r["post_parent"] && ! in_array( $r["post_parent"], $ids ) ) { $r["post_parent"] = "0"; } c_line( "posts", $r ); }
$left = array();
foreach ( c_rows( "SELECT meta_id, post_id, meta_key FROM {$p}postmeta WHERE post_id IN " . c_ids( $ids ) . " ORDER BY meta_id" ) as $r ) { $how = $list["postmeta"][ $r["meta_key"] ] ?? null;
  $v = $how ? c_value( c_rows( "SELECT meta_value AS v FROM {$p}postmeta WHERE meta_id = " . (int) $r["meta_id"] )[0]["v"], $how ) : null; if ( null === $v ) { $left[ "postmeta " . $r["meta_key"] ] = 1; continue; } c_line( "postmeta", $r + array( "meta_value" => $v ), c_tree( $v ) ); }
$tt = c_rows( "SELECT term_taxonomy_id, term_id, taxonomy, description, parent, count FROM {$p}term_taxonomy WHERE taxonomy IN " . c_in( $list["taxonomies"] ) . " ORDER BY term_taxonomy_id" ); foreach ( $tt as $r ) { c_line( "term_taxonomy", $r ); } $term = array_column( $tt, "term_id" );
foreach ( c_rows( "SELECT term_id, name, slug, term_group FROM {$p}terms WHERE term_id IN " . c_ids( $term ) . " ORDER BY term_id" ) as $r ) { c_line( "terms", $r ); }
foreach ( c_rows( "SELECT object_id, term_taxonomy_id, term_order FROM {$p}term_relationships WHERE object_id IN " . c_ids( $ids ) . " AND term_taxonomy_id IN " . c_ids( array_column( $tt, "term_taxonomy_id" ) ) . " ORDER BY object_id, term_taxonomy_id" ) as $r ) { c_line( "term_relationships", $r ); }
foreach ( c_rows( "SELECT meta_id, term_id, meta_key FROM {$p}termmeta WHERE term_id IN " . c_ids( $term ) . " ORDER BY meta_id" ) as $r ) { $how = $list["termmeta"][ $r["meta_key"] ] ?? null;
  $v = $how ? c_value( c_rows( "SELECT meta_value AS v FROM {$p}termmeta WHERE meta_id = " . (int) $r["meta_id"] )[0]["v"], $how ) : null; if ( null === $v ) { $left[ "termmeta " . $r["meta_key"] ] = 1; continue; } c_line( "termmeta", $r + array( "meta_value" => $v ), c_tree( $v ) ); }
foreach ( c_rows( "SELECT option_id, option_name, autoload FROM {$p}options ORDER BY option_name, option_id" ) as $r ) { $n = $r["option_name"]; $bn = 0 === strpos( $n, $p ) && "wp_user_roles" === "wp_" . substr( $n, strlen( $p ) ) ? "{prefix}user_roles" : $n; $how = $list["options"][ $bn ] ?? null;
  if ( ! $how ) { if ( ! preg_match( "~^_(site_)?transient_~", $n ) ) { $left[ "option " . $n ] = 1; } continue; } $v = c_value( c_rows( "SELECT option_value AS v FROM {$p}options WHERE option_id = " . (int) $r["option_id"] )[0]["v"], $how );
  if ( null === $v ) { c_stop( "option_not_as_list" ); } c_line( "options", array( "option_name" => $bn, "option_value" => $v, "autoload" => $r["autoload"] ) ); }
foreach ( $list["tables"] as $t => $c ) { if ( in_array( $t, $bare, true ) ) { foreach ( c_rows( "SELECT `" . implode( "`, `", $c ) . "` FROM `{$p}{$t}` ORDER BY " . implode( ", ", range( 1, count( $c ) ) ) ) as $r ) { c_line( $t, $r ); } } }
// the places that stay, as they are: aib-cloud-host shows them only as a name may be shown
$names = array_keys( $left ); sort( $names, SORT_STRING );
c_out( array( "end" => (object) $GLOBALS["c_n"], "left" => array_map( "base64_encode", $names ) ) );
