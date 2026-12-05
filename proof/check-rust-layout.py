import json
import re
import sys


def parse_sizes(path):
    types = {}
    current = None
    offset = 0
    variant = None
    discriminant = 0
    for line in open(path, encoding='utf-8-sig'):
        match = re.match(r'print-type-size type: `(.+)`: (\d+) bytes, alignment: (\d+) bytes', line)
        if match:
            name, size, alignment = match.groups()
            current = types.setdefault(name, {'size': int(size), 'alignment': int(alignment), 'fields': {}})
            offset = discriminant = 0
            variant = None
            continue
        if current is None:
            continue
        match = re.match(r'print-type-size\s+discriminant: (\d+) bytes', line)
        if match:
            discriminant = int(match[1])
            current['fields']['Tag'] = 0
            offset = discriminant
        match = re.match(r'print-type-size\s+variant `(.+)`:', line)
        if match:
            variant = match[1]
            offset = discriminant
        match = re.match(r'print-type-size\s+padding: (\d+) bytes', line)
        if match:
            offset += int(match[1])
        match = re.match(r'print-type-size\s+field `\.(.+)`: (\d+) bytes', line)
        if match:
            member, size = match.groups()
            if variant and member == '0':
                member = {'Some': 'Value', 'Ok': 'OkValue', 'Err': 'ErrValue'}.get(variant, variant + 'Value')
            current['fields'][member] = offset
            offset += int(size)
    return types


def split_generic(name):
    opening = name.find('<')
    if opening < 0 or not name.endswith('>'):
        return None
    depth = 0
    start = opening + 1
    for index in range(opening, len(name)):
        char = name[index]
        if char == '<':
            depth += 1
        elif char == '>':
            depth -= 1
            if depth == 0 and index != len(name) - 1:
                return None
        elif char == ',' and depth == 1:
            return name[:opening], [name[start:index], name[index + 1:-1]]
    if depth == 0:
        return name[:opening], [name[start:-1]]
    return None


def rust_name(name, wire_inner=False):
    known = {'String': 'interoptopus::ffi::String', 'Version': 'interoptopus::pattern::guard::Version',
             'Currency': 'interoptopus_delphi_types::Currency', 'TDateTime': 'interoptopus_delphi_types::TDateTime',
             'ByteBool': 'interoptopus_delphi_types::ByteBool', 'WordBool': 'interoptopus_delphi_types::WordBool',
             'LongBool': 'interoptopus_delphi_types::LongBool', 'Bool': 'interoptopus::ffi::Bool',
             'CChar': 'interoptopus::ffi::CChar', 'CStrPtr': "interoptopus::ffi::CStrPtr<'_>",
             'ServiceCreationCallback': 'service_disposal::ServiceCreationCallback',
             'c_void': 'std::ffi::c_void', '*const T': '*const u8', '*mut T': '*mut u8'}
    if wire_inner and name == 'String':
        return 'std::string::String'
    if name in known:
        return known[name]
    generic = split_generic(name)
    if generic:
        outer, args = generic
        if outer == 'Wire':
            return f'interoptopus::wire::Wire<{rust_name(args[0].strip(), wire_inner=True)}>'
        if wire_inner and outer in ('Vec', 'Option', 'HashMap'):
            qualified = {'Vec': 'std::vec::Vec', 'Option': 'std::option::Option',
                         'HashMap': 'std::collections::HashMap'}[outer]
            return qualified + '<' + ', '.join(rust_name(item.strip(), wire_inner=True) for item in args) + '>'
        args = [rust_name(item.strip().replace('*const T', '*const ProbeService') if outer == 'Result' else item.strip())
                for item in args]
        if outer in ('Result', 'Option', 'Vec'):
            if outer != 'Result':
                args = args[:1]
            return f'interoptopus::ffi::{outer}<' + ', '.join(args) + '>'
        if outer in ('Slice', 'SliceMut'):
            return f"interoptopus::ffi::{outer}<'_, {args[0]}>"
    if name.startswith('extern "C" fn(') and name.endswith(' -> ()'):
        return name[:-6]
    return name


def check(manifest_path, report_path, *compiler_paths):
    manifest = json.load(open(manifest_path, encoding='utf-8-sig'))
    report = open(report_path, encoding='utf-8-sig').read()
    sizes = {}
    for compiler_path in compiler_paths:
        for name, layout in parse_sizes(compiler_path).items():
            if name in sizes and (sizes[name]['size'] != layout['size'] or sizes[name]['alignment'] != layout['alignment']):
                raise ValueError(f'Inconsistent compiler layouts for {name}')
            sizes[name] = layout
    for entry in manifest['types']:
        name = entry['name']
        measured = re.search(r'^RUST ' + re.escape(name) + r' size=(\d+) alignment=(\d+) enclosing_value_offset=(\d+) enclosing_size=(\d+)$', report, re.M)
        if not measured:
            raise ValueError(f'Rust layout report omitted {name}')
        for value, key in zip(measured.groups(), ('size', 'alignment', 'enclosing_value_offset', 'enclosing_size')):
            if int(value) != entry[key]:
                raise ValueError(f'Rust layout mismatch {name}.{key}: model={entry[key]} Rust={value}')
        reference_name = rust_name(name)
        enclosing_name = f'compiler_layout::Enclosing<{reference_name}>'
        enclosing = sizes.get(enclosing_name)
        if not enclosing:
            raise ValueError(f'-Zprint-type-sizes omitted {enclosing_name}')
        if enclosing['size'] != entry['enclosing_size'] or enclosing['alignment'] != entry['alignment'] or enclosing['fields'].get('payload') != entry['enclosing_value_offset']:
            raise ValueError(f'Compiler enclosing layout mismatch {name}')
        reference = sizes.get(reference_name)
        field_reference = sizes.get('interoptopus::wire::buffer::WireBuffer') if name.startswith('Wire<') else reference
        callback_fields = {field['name'] for field in entry['fields']} >= {'Callback', 'Destructor'}
        if name.startswith('Wire<') and not field_reference:
            field_reference = sizes.get('interoptopus::wire::WireBuffer')
        for field in entry['fields']:
            direct = re.search(r'^FIELD ' + re.escape(name + '.' + field['name']) + r' offset=(\d+)$', report, re.M)
            if direct and int(direct[1]) != field['offset']:
                raise ValueError(f'Rust field offset mismatch {name}.{field["name"]}')
            if not field_reference:
                raise ValueError(f'-Zprint-type-sizes omitted record {reference_name}')
            member = {'Data': 'ptr', 'Len': 'len', 'Capacity': 'capacity', 'Callback': 'callback', 'Destructor': 'destructor'}.get(field['name'], field['name'])
            if callback_fields and field['name'] == 'Data':
                member = 'data'
            if name.startswith(('Slice<', 'SliceMut<')) and field['name'] == 'Data':
                member = 'data'
            if name.startswith('Wire<') and field['name'] == 'Data':
                member = 'data'
            if field_reference['fields'].get(member) != field['offset']:
                raise ValueError(f'Compiler field offset mismatch {name}.{field["name"]}: {field_reference["fields"].get(member)} versus {field["offset"]}')
        if reference and (reference['size'] != entry['size'] or reference['alignment'] != entry['alignment']):
            raise ValueError(f'Compiler type layout mismatch {name}')
    print('PASS model, compiled Rust, print-type-sizes and enclosing-record layouts')


if __name__ == '__main__':
    try:
        check(*sys.argv[1:])
    except (ValueError, KeyError) as error:
        print(error)
        sys.exit(1)
