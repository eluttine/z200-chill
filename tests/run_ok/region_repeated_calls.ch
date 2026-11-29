SYNMODE Base = MODULE SPEC
  GRANT Put, Get;
  NEWMODE Cell = STRUCT(n INT);
  DCL Ptr REF Cell INIT := NULL;
  Put: PROC(n INT) END Put;
  Get: PROC() RETURNS(INT) END Get;
END Base;

SYNMODE Base = MODULE BODY
  Put: PROC(n INT);
    Ptr := ALLOCATE(Cell, [n]);
  END Put;
  Get: PROC() RETURNS(INT);
    RETURN Ptr->.n;
  END Get;
END Base;

SYNMODE R = REGION SPEC BASED_ON Base
END R;
SYNMODE R = REGION BODY BASED_ON Base
END R;

M: MODULE
  SEIZE R;
  DCL r R;
  DCL i INT;
  DO FOR i := 1 TO 5;
    r.Put(i);
    ASSERT r.Get() = i;
  OD;
END M;
