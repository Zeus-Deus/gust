# shellcheck shell=bash
# Search everywhere (Ctrl+F): from any folder, with a typing mistake, opening
# the folder, and nothing left behind on disk. HOME is the fixture.
say "51 · search everywhere"
stop_gust
EVERY="$FIXTURE/everywhere-here"
rm -rf "$EVERY"
mkdir -p "$EVERY/Papers/Lighthouse" "$EVERY/other"
touch "$EVERY/Papers/quarterly-zeppelin.pdf" "$EVERY/Papers/Lighthouse/plan.txt"
start_gust "$EVERY/other"
wait_for "d['model']['settled']" "True" 15 >/dev/null

ctrl f
wait_for "d['everywhereOpen']" "True" 5 >/dev/null
expect "Ctrl+F opens search everywhere" "d['everywhereOpen']" "True"
typ "zepelin"
wait_for "d['everywhereSettled']" "True" 15 >/dev/null
expect "a misspelt name in another folder is found" \
  "d['everywhereResults'][0]" "Home/everywhere-here/Papers/quarterly-zeppelin.pdf"
shot 51-search-everywhere

# A file made while Gust runs is found the next time the box opens.
key Escape
expect "Esc closes it" "d['everywhereOpen']" "False"
touch "$EVERY/Papers/brand-new-zeppelin.pdf"
ctrl f
typ "brand zeppelin"
wait_for "d['everywhereResults'][:1]" "['Home/everywhere-here/Papers/brand-new-zeppelin.pdf']" 15 >/dev/null
expect "a new file is found" "d['everywhereResults'][0]" "Home/everywhere-here/Papers/brand-new-zeppelin.pdf"
vm wtype -M ctrl -k Return -m ctrl >/dev/null 2>&1
wait_for "d['everywhereOpen']" "False" 5 >/dev/null
expect_location "Ctrl+Enter shows it in its folder" "$EVERY/Papers"
wait_for "d['model']['cursor_name']" "brand-new-zeppelin.pdf" 5 >/dev/null
expect "with the cursor on it" "d['model']['cursor_name']" "brand-new-zeppelin.pdf"

ctrl f
typ "lighthouse"
wait_for "d['everywhereSettled']" "True" 15 >/dev/null
key Return
expect_location "Enter opens a folder" "$EVERY/Papers/Lighthouse"

ctrl f
typ "plan"
ctrl f
wait_for "d['searchBarActive']" "True" 5 >/dev/null
expect "Ctrl+F again searches only this folder, for the same words" \
  "(d['everywhereOpen'], d['searchText'])" "(False, 'plan')"
key Escape
if grep -rqs "zeppelin" "$FIXTURE/.cache/gust" "$FIXTURE/.local/state/gust" "$FIXTURE/.config/gust"; then
  bad "a searched name was written to disk"
else
  ok "no name is written to disk"
fi
stop_gust
start_gust "$FIXTURE"
