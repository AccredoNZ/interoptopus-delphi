import json
import re
import sys


def check(manifest_path, actual_path):
    expected = json.load(open(manifest_path, encoding='utf-8'))
    actual = open(actual_path, encoding='utf-8-sig').read()
    for entry in expected['types']:
        label = entry['name'] + '#' + entry['id']
        for key, value in [('size', entry['size']), ('alignment', entry['enclosing_value_offset']), ('enclosing_size', entry['enclosing_size'])]:
            pattern = r'^LAYOUT ' + re.escape(label) + ' ' + key + r'=(\d+)\s*$'
            match = re.search(pattern, actual, re.M)
            if not match or int(match[1]) != value:
                raise ValueError(f"layout mismatch {entry['name']} {key}: expected {value}, measured {match[1] if match else 'missing'}")
        for field in entry['fields']:
            pattern = r'^LAYOUT ' + re.escape(label + '.' + field['name']) + r' offset=(\d+)\s*$'
            match = re.search(pattern, actual, re.M)
            if not match or int(match[1]) != field['offset']:
                raise ValueError(f"layout mismatch {entry['name']}.{field['name']}: expected {field['offset']}, measured {match[1] if match else 'missing'}")
    print('PASS Delphi layout sizes, field offsets and enclosing-record alignment')


if __name__ == '__main__':
    try:
        check(*sys.argv[1:])
    except (ValueError, KeyError) as error:
        print(error)
        sys.exit(1)
