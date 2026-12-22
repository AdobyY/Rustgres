/** The functions of Postgres that people write most, with what they take and return. */
export const BUILTINS = `
abs(number) → number
age(timestamp [, timestamp]) → interval
array_agg(value) → array
array_length(array, dimension) → integer
array_to_string(array, delimiter [, null_text]) → text
avg(number) → number
bool_and(boolean) → boolean
bool_or(boolean) → boolean
btrim(text [, characters]) → text
cardinality(array) → integer
ceil(number) → number
char_length(text) → integer
clock_timestamp() → timestamptz
coalesce(value [, ...]) → value
concat(value [, ...]) → text
concat_ws(separator, value [, ...]) → text
count(value) → bigint
cume_dist() → double precision
current_setting(name [, missing_ok]) → text
date_bin(stride, source, origin) → timestamp
date_part(field, source) → double precision
date_trunc(field, source [, time_zone]) → timestamp
dense_rank() → bigint
encode(bytes, format) → text
exp(number) → number
extract(field FROM source) → numeric
first_value(value) → value
floor(number) → number
format(format_text [, value ...]) → text
gen_random_uuid() → uuid
generate_series(start, stop [, step]) → set
greatest(value [, ...]) → value
initcap(text) → text
json_agg(value) → json
json_build_object(key, value [, ...]) → json
jsonb_agg(value) → jsonb
jsonb_array_elements(jsonb) → set of jsonb
jsonb_build_array(value [, ...]) → jsonb
jsonb_build_object(key, value [, ...]) → jsonb
jsonb_each(jsonb) → set of key, value
jsonb_object_agg(key, value) → jsonb
jsonb_object_keys(jsonb) → set of text
jsonb_pretty(jsonb) → text
jsonb_set(target, path, new_value [, create]) → jsonb
jsonb_typeof(jsonb) → text
lag(value [, offset [, default]]) → value
last_value(value) → value
lead(value [, offset [, default]]) → value
least(value [, ...]) → value
left(text, count) → text
length(text) → integer
ln(number) → number
lower(text) → text
lpad(text, length [, fill]) → text
ltrim(text [, characters]) → text
make_date(year, month, day) → date
make_interval([years, months, ...]) → interval
max(value) → value
md5(text) → text
min(value) → value
mod(number, divisor) → number
nextval(sequence) → bigint
now() → timestamptz
nth_value(value, n) → value
ntile(buckets) → integer
nullif(value, value) → value
percent_rank() → double precision
percentile_cont(fraction) → value
percentile_disc(fraction) → value
pg_size_pretty(bytes) → text
pg_sleep(seconds) → void
pg_total_relation_size(relation) → bigint
position(text IN text) → integer
power(number, exponent) → number
quote_ident(text) → text
quote_literal(value) → text
random() → double precision
rank() → bigint
regexp_match(text, pattern [, flags]) → text[]
regexp_matches(text, pattern [, flags]) → set of text[]
regexp_replace(text, pattern, replacement [, flags]) → text
regexp_split_to_array(text, pattern) → text[]
repeat(text, count) → text
replace(text, from, to) → text
reverse(text) → text
right(text, count) → text
round(number [, places]) → number
row_number() → bigint
row_to_json(record) → json
rpad(text, length [, fill]) → text
rtrim(text [, characters]) → text
setval(sequence, value [, is_called]) → bigint
sign(number) → number
split_part(text, delimiter, n) → text
sqrt(number) → number
starts_with(text, prefix) → boolean
stddev(number) → number
string_agg(text, delimiter) → text
string_to_array(text, delimiter) → text[]
strpos(text, part) → integer
substring(text [FROM start] [FOR count]) → text
sum(number) → number
to_char(value, format) → text
to_date(text, format) → date
to_json(value) → json
to_jsonb(value) → jsonb
to_number(text, format) → numeric
to_timestamp(seconds) → timestamptz
to_tsquery([config,] query) → tsquery
to_tsvector([config,] text) → tsvector
trim([BOTH | LEADING | TRAILING] [characters FROM] text) → text
trunc(number [, places]) → number
unnest(array [, ...]) → set
upper(text) → text
variance(number) → number
width_bucket(value, low, high, count) → integer
`.trim().split("\n");
